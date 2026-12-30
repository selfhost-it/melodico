//! Historical book exports are create-only. A failed operation joins the same
//! private retry queue as a confirmed import. Each work has its own book ID.
use super::{
    Finding, Item, Outcome, Part,
    inspect::{self, Source},
};
use crate::book_sync::{self, write};
use melodico_core::{collection, config::media::Reason, db::Db, settings::storage::Destination};
use std::path::Path;

pub(super) async fn source(
    db: &Db,
    data: &Path,
    item: Item,
    planned_cover: bool,
) -> sqlx::Result<Result<Source, Finding>> {
    let id = item.id;
    let directory = write::folder(db, id).await?;
    let mut state = book_sync::snapshot(db.read().acquire().await?.as_mut(), id).await?;
    let (filename, bytes, limit) = if item.part == Part::BookCover {
        if state.cover.conflict {
            return Ok(Err(Finding::Conflict));
        }
        if state.cover.pending {
            return Ok(Err(Finding::Pending));
        }
        let Some((reference, hash)) = write::image(db, id).await? else {
            return Ok(Err(Finding::Missing));
        };
        let data = data.to_owned();
        let data = tokio::task::spawn_blocking(move || write::picture(&data, &reference, &hash))
            .await
            .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        let Ok(bytes) = data else {
            return Ok(Err(Finding::Missing));
        };
        ("cover.jpg", bytes, crate::covers::MAX_BYTES)
    } else {
        if state.blocked() || (state.baseline.is_none() && !state.file.is_null()) {
            return Ok(Err(Finding::Conflict));
        }
        if state.pending {
            return Ok(Err(Finding::Pending));
        }
        if planned_cover && let Some(updated) = state.cover.updated_at {
            state.visible["cover"] =
                serde_json::json!({"path":"cover.jpg","source":"openlibrary","updatedAt":updated});
        }
        let Ok(bytes) = collection::encode_audiobook(&state.visible) else {
            return Ok(Err(Finding::Conflict));
        };
        (collection::FILE_NAME, bytes, collection::MAX_BYTES as u64)
    };
    Ok(Ok(Source {
        directory,
        filename: filename.into(),
        bytes,
        limit,
        audio: None,
        lines: Vec::new(),
    }))
}

pub(super) async fn copy(db: &Db, root: &Path, data: &Path, item: Item) -> sqlx::Result<Outcome> {
    let _guard = book_sync::GATE.lock().await;
    let _settings = db.transfer_gate.lock().await;
    let category = item.part.category();
    if !super::worker::selection(db, item.part)
        .await?
        .contains(&category)
        || category.read(db.read().acquire().await?.as_mut()).await? != Destination::Album
    {
        return Ok(Outcome::Kept);
    }
    let id = item.id;
    let finding = match inspect::check(db, root, data, item).await {
        Err(sqlx::Error::RowNotFound) => return Ok(Outcome::Kept),
        other => other?,
    };
    let mut state = book_sync::snapshot(db.read().acquire().await?.as_mut(), id).await?;
    let picture = item.part == Part::BookCover;
    let full = if picture {
        state.cover.failure
    } else {
        state.failure
    } == Some(Reason::OutOfSpace);
    match finding {
        Finding::Available(_) | Finding::Denied(_) => {}
        Finding::Pending if full => {}
        Finding::Missing => return Ok(Outcome::Failed(Reason::Missing)),
        _ => return Ok(Outcome::Kept),
    }
    if picture {
        if state.cover.managed.is_some() {
            return Ok(Outcome::Kept);
        }
        state.cover.pending = true;
    } else {
        if state.baseline.is_some() || !state.file.is_null() {
            return Ok(Outcome::Kept);
        }
        state.pending = true;
    }
    book_sync::save(db.write().acquire().await?.as_mut(), id, &state).await?;
    let failure = if picture {
        write::cover(db, root, data, id).await?
    } else {
        book_sync::flush(db, root, id).await?
    };
    if let Some(reason) = failure {
        return Ok(Outcome::Failed(reason));
    }
    let saved = book_sync::load(db.read().acquire().await?.as_mut(), id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)?;
    Ok(
        if (picture && !saved.cover.pending) || (!picture && !saved.pending) {
            Outcome::Written
        } else {
            Outcome::Kept
        },
    )
}

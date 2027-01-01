//! Historical copies are create-only. In particular, adding a transcript or image
//! cannot opt an existing document into a rewrite, even if metadata uses the folder.
use super::{Finding, Item, Part, inspect};
use crate::{
    covers, fingerprint, lyrics, portable,
    publish::{self, Target},
    sync,
};
use melodico_core::{
    config::media::Reason,
    db::Db,
    settings::storage::{Category, Destination},
};
use serde_json::json;
use std::{io, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Written,
    Kept,
    Failed(Reason),
}

impl Item {
    pub fn kind(self) -> &'static str {
        match self.part {
            Part::Cover => "cover",
            Part::Portrait => "portrait",
            Part::ArtistPhoto => "artist_photos",
            Part::ArtistProfile => "artist_metadata",
            Part::Lyrics => "lyrics",
            Part::Metadata => "metadata",
            Part::BookMetadata => "book_metadata",
            Part::BookCover => "book_cover",
        }
    }
}

pub(crate) fn verify(root: &Path, recordings: Vec<(String, String)>) -> io::Result<()> {
    if recordings.is_empty() {
        return Err(io::ErrorKind::NotFound.into());
    }
    for (path, expected) in recordings {
        let file = lyrics::open_audio(root, Path::new(&path))?;
        let found = fingerprint::opened(file)?;
        if expected != found {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
    }
    Ok(())
}

async fn inspect_current(
    db: &Db,
    root: &Path,
    item: Item,
    source: inspect::Source,
) -> sqlx::Result<(inspect::Source, io::Result<Finding>)> {
    let recordings = super::inspect::recordings(db, item).await?;
    let root = root.to_owned();
    tokio::task::spawn_blocking(move || {
        let result = source.check(&root, false);
        let checked = if matches!(result, Finding::Available(_) | Finding::Denied(_)) {
            verify(&root, recordings).map(|()| result)
        } else {
            Ok(result)
        };
        (source, checked)
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))
}

async fn document(
    db: &Db,
    root: &Path,
    item: Item,
    data: &Path,
    selection: &[Category],
) -> sqlx::Result<Outcome> {
    let mut state = portable::current(db.read().acquire().await?.as_mut(), item.album).await?;
    if state.pending
        || state.keep_database
        || state.issue.is_some()
        || !state.conflicts.is_empty()
        || !state.file.is_null()
        || state.baseline_hash.is_some()
        || state.observed_hash.is_some()
    {
        return Ok(Outcome::Kept);
    }
    state.pending = true;
    state.export_recordings = Some(inspect::recordings(db, item).await?);
    super::references::include(db, root, data, item.album, selection, &mut state).await?;
    let mut tx = db.begin_write().await?;
    portable::save(&mut tx, item.album, &state).await?;
    tx.commit().await?;
    if let Some(reason) = sync::flush(db, root, item.album).await? {
        return Ok(Outcome::Failed(reason));
    }
    let saved = portable::load(db.read().acquire().await?.as_mut(), item.album).await?;
    Ok(
        if saved.is_some_and(|s| !s.pending && s.baseline_hash.is_some()) {
            Outcome::Written
        } else {
            Outcome::Kept
        },
    )
}

async fn write(
    db: &Db,
    root: &Path,
    item: Item,
    source: inspect::Source,
) -> sqlx::Result<io::Result<()>> {
    let Some(permit) = item.part.category().album_permit(db).await? else {
        return Ok(Err(io::ErrorKind::AlreadyExists.into()));
    };
    let root = root.to_owned();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if let Some(audio) = source.audio {
            lyrics::open_audio(&root, &audio)?;
            return lyrics::write_sidecar(&root, &audio, &source.lines);
        }
        covers::portable::check_reference(&portable::directory(&root, &source.directory)?)?;
        publish::write(&root, &source.directory, Target::Cover, &source.bytes, None).map(|_| ())
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))
}

async fn record(
    db: &Db,
    item: Item,
    result: Outcome,
    revision: &str,
    conflict: bool,
) -> sqlx::Result<Outcome> {
    let mut tx = db.begin_write().await?;
    if let Outcome::Failed(reason) = result {
        sqlx::query(
            "INSERT INTO collection_failures(album_id,kind,item_id,reason,revision,conflict,categories)
            VALUES(?,?,?,?,?,?,coalesce((SELECT categories FROM collection_transfer),'[]')) ON CONFLICT(album_id,kind,item_id) DO UPDATE SET
            reason=excluded.reason,revision=excluded.revision,conflict=excluded.conflict",
        )
        .bind(item.album)
        .bind(item.kind())
        .bind(item.id)
        .bind(json!(reason).to_string())
        .bind(revision)
        .bind(conflict)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query("DELETE FROM collection_failures WHERE album_id=? AND kind=? AND item_id=?")
            .bind(item.album)
            .bind(item.kind())
            .bind(item.id)
            .execute(&mut *tx)
            .await?;
        if result == Outcome::Written && item.part == Part::Cover {
            covers::portable::exported(&mut tx, item.album, revision).await?;
        } else if result == Outcome::Written {
            sqlx::query(
                "INSERT OR IGNORE INTO collection_copies(album_id,kind,item_id) VALUES(?,?,?)",
            )
            .bind(item.album)
            .bind(item.kind())
            .bind(item.id)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(result)
}

async fn resume_document(db: &Db, root: &Path, item: Item) -> sqlx::Result<Outcome> {
    let state = portable::load(db.read().acquire().await?.as_mut(), item.album).await?;
    if state.is_none_or(|s| s.failure != Some(Reason::OutOfSpace) || s.baseline_hash.is_some()) {
        return Ok(Outcome::Kept);
    }
    if let Some(reason) = sync::flush(db, root, item.album).await? {
        return Ok(Outcome::Failed(reason));
    }
    let saved = portable::load(db.read().acquire().await?.as_mut(), item.album).await?;
    Ok(if saved.is_some_and(|s| !s.pending) {
        Outcome::Written
    } else {
        Outcome::Kept
    })
}

mod artist;

/// Check every source again under its album guard. A historical copy may never
/// replace a personal file or become a source of authority over it on retry.
pub async fn copy(
    db: &Db,
    root: &Path,
    data: &Path,
    item: Item,
    retry: bool,
) -> sqlx::Result<Outcome> {
    if item.part == Part::Portrait {
        return Ok(Outcome::Kept);
    }
    if item.part.is_book() {
        return super::books::copy(db, root, data, item).await;
    }
    let _guard = sync::lock(item.album).await;
    let _gate = db.transfer_gate.lock().await;
    let category = item.part.category();
    if category.read(db.read().acquire().await?.as_mut()).await? != Destination::Album {
        return Ok(Outcome::Kept);
    }
    let queued=sqlx::query_as::<_,(String,bool,String)>(
        "SELECT revision,conflict,categories FROM collection_failures WHERE album_id=? AND kind=? AND item_id=?")
        .bind(item.album).bind(item.kind()).bind(item.id).fetch_optional(db.read()).await?;
    let selection = if retry {
        let Some((_, _, prior)) = &queued else {
            return Ok(Outcome::Kept);
        };
        serde_json::from_str::<Vec<Category>>(prior).unwrap_or_default()
    } else {
        super::worker::selection(db, item.part).await?
    };
    if !retry && !selection.contains(&category) {
        return Ok(Outcome::Kept);
    }
    if matches!(item.part, Part::ArtistPhoto | Part::ArtistProfile)
        && !artist::belongs(db, item).await?
    {
        return record(db, item, Outcome::Kept, "", false).await;
    }
    // A prior conflict never grants permission to create or replace a file.
    // A read-only comparison can retire it, even after a missing archive or
    // an inaccessible volume temporarily prevented us from comparing bytes.
    if queued.as_ref().is_some_and(|(_, conflict, _)| *conflict) {
        return match inspect::check(db, root, data, item).await {
            Ok(Finding::Matching) | Err(sqlx::Error::RowNotFound) => {
                record(db, item, Outcome::Kept, "", false).await
            }
            Ok(_) => Ok(Outcome::Kept),
            Err(error) => Err(error),
        };
    }
    if matches!(item.part, Part::ArtistPhoto | Part::ArtistProfile) {
        return artist::shared_copy(db, root, data, item, queued.is_some()).await;
    }
    let source = match inspect::source(db, Some(root), data, item).await {
        Ok(Ok(source)) => source,
        Ok(Err(Finding::Missing)) => {
            return record(db, item, Outcome::Failed(Reason::Missing), "", false).await;
        }
        Ok(Err(Finding::Pending)) if item.part == Part::Metadata && !retry => {
            return resume_document(db, root, item).await;
        }
        Ok(Err(_)) => return Ok(Outcome::Kept),
        Err(sqlx::Error::RowNotFound) => return record(db, item, Outcome::Kept, "", false).await,
        Err(e) => return Err(e),
    };
    let (source, finding) = inspect_current(db, root, item, source).await?;
    let revision = covers::hash(&source.bytes);
    let finding = match finding {
        Ok(finding) => finding,
        Err(e) => {
            return record(
                db,
                item,
                Outcome::Failed(sync::reason(&e)),
                &revision,
                e.kind() == io::ErrorKind::AlreadyExists,
            )
            .await;
        }
    };
    if finding == Finding::Matching {
        return record(db, item, Outcome::Kept, &revision, false).await;
    }
    if let Some((expected, _, _)) = &queued {
        if finding == Finding::Conflict || (!expected.is_empty() && expected != &revision) {
            return record(db, item, Outcome::Failed(Reason::Io), &revision, true).await;
        }
    } else if finding == Finding::Conflict {
        return Ok(Outcome::Kept);
    }
    if item.part == Part::Metadata {
        let result = document(db, root, item, data, &selection).await?;
        if queued.is_some() {
            record(db, item, Outcome::Kept, "", false).await?;
        }
        return Ok(result);
    }
    let (outcome, conflict) = match write(db, root, item, source).await? {
        Ok(()) => (Outcome::Written, false),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (Outcome::Failed(Reason::Io), true),
        Err(e) => (Outcome::Failed(sync::reason(&e)), false),
    };
    record(db, item, outcome, &revision, conflict).await
}

pub async fn retry(
    db: &Db,
    root: &Path,
    data: &Path,
    cancelled: impl Fn() -> bool,
) -> sqlx::Result<()> {
    let rows = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT album_id, kind, item_id FROM collection_failures
         ORDER BY album_id, kind='metadata',kind,item_id",
    )
    .fetch_all(db.read())
    .await?;
    for (album, kind, id) in rows {
        if cancelled() {
            break;
        }
        let part = match kind.as_str() {
            "metadata" => Part::Metadata,
            "artist_metadata" => Part::ArtistProfile,
            "artist_photos" => Part::ArtistPhoto,
            "cover" => Part::Cover,
            "lyrics" => Part::Lyrics,
            _ => continue,
        };
        copy(db, root, data, Item { album, part, id }, true).await?;
    }
    Ok(())
}

use super::{GATE, State, load, now, project, read, reconcile, save};
use crate::{
    covers, fingerprint, lyrics,
    publish::{self, Target},
    sync,
};
use melodico_core::{collection, config::media::Reason, db::Db, settings::storage::Category};
use serde_json::{Value, json};
use std::{
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};
use tokio::task::spawn_blocking;

pub(crate) async fn folder(db: &Db, id: i64) -> sqlx::Result<PathBuf> {
    sqlx::query_scalar::<_, String>(
        "SELECT folder_path FROM audiobooks WHERE id=? AND missing_since IS NULL",
    )
    .bind(id)
    .fetch_one(db.read())
    .await
    .map(PathBuf::from)
}

pub(crate) async fn image(db: &Db, id: i64) -> sqlx::Result<Option<(String, String)>> {
    sqlx::query_as("SELECT json_extract(override_values,'$.cover_ref'),json_extract(override_values,'$.cover_hash')
        FROM audiobooks WHERE id=? AND missing_since IS NULL AND json_extract(override_values,'$.cover_ref') IS NOT NULL")
        .bind(id).fetch_optional(db.read()).await
}

pub(crate) fn picture(data: &Path, reference: &str, hash: &str) -> io::Result<Vec<u8>> {
    if reference.is_empty() || !reference.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ErrorKind::InvalidInput.into());
    }
    let bytes = covers::read(
        Some(data),
        data,
        "folder",
        &format!("openlibrary/covers/{reference}.jpg"),
    )?;
    if covers::hash(&bytes) != hash {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

pub(super) fn verify(root: &Path, path: &Path, files: &Value) -> io::Result<()> {
    let Some(list) = files.as_array().filter(|v| !v.is_empty()) else {
        return Err(ErrorKind::InvalidData.into());
    };
    for file in list {
        let name = file["path"].as_str().ok_or(ErrorKind::InvalidData)?;
        let audio = lyrics::open_audio(root, &path.join(name))?;
        if fingerprint::opened(audio)? != file["fingerprint"] {
            return Err(ErrorKind::AlreadyExists.into());
        }
    }
    Ok(())
}

pub(crate) fn check_reference(folder: &std::fs::File) -> io::Result<()> {
    covers::portable::check_document_reference(crate::portable::read_with(
        folder,
        collection::read_audiobook,
    ))
}

pub(crate) async fn cover(
    db: &Db,
    root: &Path,
    data: &Path,
    id: i64,
) -> sqlx::Result<Option<Reason>> {
    let Some(permit) = Category::AudiobookCovers.album_permit(db).await? else {
        return Ok(None);
    };
    let Some(mut state) = load(db.read().acquire().await?.as_mut(), id).await? else {
        return Ok(None);
    };
    if !state.cover.pending {
        return Ok(None);
    }
    let path = folder(db, id).await?;
    let image = image(db, id).await?;
    let expected = state.cover.managed.clone();
    let files = state.tags["files"].clone();
    let root = root.to_path_buf();
    let data = data.to_path_buf();
    let result = spawn_blocking(move || {
        let _permit = permit;
        verify(&root, &path, &files)?;
        let dir = crate::portable::directory(&root, &path)?;
        if publish::existing(&dir, "cover.jpg", covers::MAX_BYTES)? != expected {
            return Err(ErrorKind::AlreadyExists.into());
        }
        if let Some((reference, hash)) = image {
            check_reference(&dir)?;
            if Some(&hash) == expected.as_ref() {
                return Ok(Some(hash));
            }
            let bytes = picture(&data, &reference, &hash)?;
            publish::write(&root, &path, Target::BookCover, &bytes, expected.as_deref()).map(Some)
        } else {
            if let Some(hash) = expected {
                publish::remove_cover(&root, &path, &hash)?;
            }
            Ok(None)
        }
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    state.cover.failure = None;
    match result {
        Ok(hash) => {
            state.cover.conflict = false;
            state.cover.managed.clone_from(&hash);
            state.cover.observed = hash;
            state.cover.pending = false;
            if state.cover.managed.is_some() {
                let updated = state
                    .cover
                    .updated_at
                    .clone()
                    .unwrap_or(now(db.read().acquire().await?.as_mut()).await?);
                state.visible["cover"] =
                    json!({"path":"cover.jpg","source":"openlibrary","updatedAt":updated});
            } else {
                super::set(&mut state.visible, "cover", &Value::Null);
            }
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => state.cover.conflict = true,
        Err(e) => state.cover.failure = Some(sync::reason(&e)),
    }
    save(db.write().acquire().await?.as_mut(), id, &state).await?;
    Ok(state.cover.failure)
}

pub(super) async fn publish_document(
    db: &Db,
    root: &Path,
    id: i64,
    state: &mut State,
) -> sqlx::Result<bool> {
    let Some(permit) = Category::AudiobookMetadata.album_permit(db).await? else {
        return Ok(false);
    };
    let path = folder(db, id).await?;
    let bytes = match collection::encode_audiobook(&state.visible) {
        Ok(bytes) => bytes,
        Err(error) => {
            state.issue = Some("invalid".into());
            state.detail = Some(error.to_string());
            return Ok(false);
        }
    };
    let files = state.tags["files"].clone();
    let expected = state.baseline.clone();
    let root = root.to_owned();
    let result = spawn_blocking(move || {
        let _permit = permit;
        verify(&root, &path, &files)?;
        let hash = covers::hash(&bytes);
        let dir = crate::portable::directory(&root, &path)?;
        if publish::existing(&dir, collection::FILE_NAME, collection::MAX_BYTES as u64)?.as_ref()
            == Some(&hash)
        {
            return Ok(hash);
        }
        publish::write(&root, &path, Target::Book, &bytes, expected.as_deref())
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    state.failure = None;
    match result {
        Ok(hash) => {
            state.published(hash);
            return Ok(true);
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => state.issue = Some("changed".into()),
        Err(e) => state.failure = Some(sync::reason(&e)),
    }
    Ok(false)
}

/// Caller holds the book gate. Never turn a preference change into an implicit retry.
pub async fn flush(db: &Db, root: &Path, id: i64) -> sqlx::Result<Option<Reason>> {
    let Some(mut state) = load(db.read().acquire().await?.as_mut(), id).await? else {
        return Ok(None);
    };
    if state.pending && !state.blocked() {
        publish_document(db, root, id, &mut state).await?;
        save(db.write().acquire().await?.as_mut(), id, &state).await?;
    }
    Ok(state.failure)
}

pub async fn refresh(db: &Db, root: &Path, id: i64) -> sqlx::Result<State> {
    let path = folder(db, id).await?;
    let root = root.to_owned();
    let doc = spawn_blocking(move || read(&root, &path))
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    let mut tx = db.begin_write().await?;
    let mut state = load(&mut tx, id).await?.ok_or(sqlx::Error::RowNotFound)?;
    let tags = state.tags.clone();
    let date = now(&mut tx).await?;
    let old = state.visible.clone();
    let mut ambiguous = false;
    if let crate::portable::Document::Valid { value, .. } = &doc {
        // A newly edited chapter list belongs to the reviewed document.
        // Keep it when publishing an otherwise unrelated metadata decision.
        if let Some((_, files, _)) =
            crate::audiobooks::portable::document_timeline(value, &tags, &state)
        {
            if state.file["files"] != value["files"] {
                state.visible["files"] = files;
            }
        } else {
            ambiguous = true;
        }
    }
    if ambiguous {
        state.issue = Some("ambiguous".into());
        state.detail = None;
    } else {
        reconcile(&mut state, doc, tags, false, &date);
    }
    if state.visible["files"] != old["files"] {
        crate::audiobooks::project_timeline(&mut tx, id, &state.visible["files"]).await?;
    }
    if state.visible == old {
        save(&mut tx, id, &state).await?;
    } else {
        project(&mut tx, id, &state).await?;
    }
    tx.commit().await?;
    Ok(state)
}

pub async fn retry(
    db: &Db,
    root: &Path,
    data: &Path,
    cancelled: impl Fn() -> bool,
) -> sqlx::Result<()> {
    let ids=sqlx::query_scalar::<_,i64>("SELECT book_id FROM book_documents JOIN audiobooks ON id=book_id
        WHERE missing_since IS NULL AND (json_extract(state,'$.pending') OR json_extract(state,'$.cover.pending'))")
        .fetch_all(db.read()).await?;
    for id in ids {
        if cancelled() {
            break;
        }
        let _guard = GATE.lock().await;
        let _settings = db.transfer_gate.lock().await;
        cover(db, root, data, id).await?;
        if refresh(db, root, id).await?.pending {
            flush(db, root, id).await?;
        }
    }
    Ok(())
}

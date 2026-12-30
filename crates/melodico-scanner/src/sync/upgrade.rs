//! An explicit album visit or playback start upgrades only a known, unchanged,
//! supported older document. This path never projects catalog data back onto it.
use super::{folder, lock};
use crate::{portable, publish};
use melodico_core::{collection, db::Db, settings::storage::Category};
use std::path::Path;
use tokio::task::spawn_blocking;

pub async fn playing(db: &Db, root: &Path, track: i64) -> sqlx::Result<()> {
    let id = sqlx::query_scalar::<_, i64>(
        "SELECT album_id FROM tracks WHERE id=? AND missing_since IS NULL",
    )
    .bind(track)
    .fetch_optional(db.read())
    .await?;
    if let Some(id) = id {
        opened(db, root, id).await?;
    }
    Ok(())
}

pub async fn opened(db: &Db, root: &Path, id: i64) -> sqlx::Result<()> {
    let _guard = lock(id).await;
    let Some(mut state) = portable::load(db.read().acquire().await?.as_mut(), id).await? else {
        return Ok(());
    };
    if state.file["schemaVersion"] != 1
        || state.pending
        || state.keep_database
        || state.issue.is_some()
        || !state.conflicts.is_empty()
    {
        return Ok(());
    }
    let Some(expected) = state.baseline_hash.clone() else {
        return Ok(());
    };
    let Some(permit) = Category::MusicMetadata.album_permit(db).await? else {
        return Ok(());
    };
    let path = folder(db, id).await?;
    let root = root.to_path_buf();
    let Ok(bytes) = collection::encode_album(&state.file) else {
        return Ok(());
    };
    let result = spawn_blocking(move || {
        let _permit = permit;
        publish::write(
            &root,
            &path,
            publish::Target::Metadata,
            &bytes,
            Some(&expected),
        )
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    let mut tx = db.begin_write().await?;
    if let Ok(hash) = result {
        state.failure = None;
        state.file["schemaVersion"] = collection::ALBUM_VERSION.into();
        state.baseline_hash = Some(hash.clone());
        state.observed_hash = Some(hash);
    } else if let Err(error) = result {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            state.issue = Some("changed".into());
        } else if Category::MusicMetadata.read(&mut tx).await?
            == melodico_core::settings::storage::Destination::Album
        {
            state.failure = Some(super::reason(&error));
        }
    }
    portable::save(&mut tx, id, &state).await?;
    tx.commit().await
}

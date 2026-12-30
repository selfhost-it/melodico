//! Shared recovery path for scheduled scans and explicit permission rechecks.
use std::path::Path;

use melodico_core::{db::Db, jobs::Job};

use crate::{
    covers::portable as artwork,
    lyrics,
    sync::{self, recovery},
};

pub(super) async fn scheduled(
    db: &Db,
    root: &Path,
    data_dir: &Path,
    job: &Job,
) -> sqlx::Result<()> {
    if !job.is_cancelled() && recovery::scheduled(db, job.id()).await? {
        retry_music(db, root, data_dir, || job.is_cancelled()).await?;
    }
    Ok(())
}

/// Retry only queued writes, using the current destinations and original file versions.
pub async fn retry_music(
    db: &Db,
    root: &Path,
    data_dir: &Path,
    cancelled: impl Fn() -> bool,
) -> sqlx::Result<()> {
    crate::artists::propagate(db, root, Some(data_dir), None, &cancelled).await?;
    for album in artwork::pending(db).await? {
        if cancelled() {
            return Ok(());
        }
        let _guard = sync::lock(album).await;
        artwork::flush(db, root, album, data_dir).await?;
    }
    if !cancelled() {
        lyrics::retry(db, root).await?;
    }
    crate::transfer::retry(db, root, data_dir, &cancelled).await?;
    for album in recovery::pending(db).await? {
        if cancelled() {
            return Ok(());
        }
        recovery::retry(db, root, album).await?;
    }
    Ok(())
}

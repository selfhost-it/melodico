//! Missing tracks: marked with `missing_since`, hidden, and deleted by a full scan after
//! `scan.missing_days` days (365 by default). Albums without tracks and folders without
//! anything go with them.

use sqlx::SqliteConnection;

pub use melodico_core::library::health::{MISSING_DAYS, missing_days};

/// Marks the tracks `ids` missing since `now`.
pub async fn mark_missing(db: &mut SqliteConnection, ids: &[i64], now: i64) -> sqlx::Result<()> {
    for id in ids {
        sqlx::query!(
            "UPDATE tracks SET missing_since = ? WHERE id = ? AND missing_since IS NULL",
            now,
            id
        )
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

/// Deletes the tracks missing for more than `days` days, and returns how many. The tracks `found`
/// stay: their files are back, even if the scan stopped before it wrote them or could not read them.
pub(crate) async fn purge(
    db: &mut SqliteConnection,
    days: i64,
    now: i64,
    found: &[i64],
) -> sqlx::Result<u64> {
    let before = now - days * 86_400;
    let found = serde_json::to_string(found).expect("track ids serialize");
    let removed = sqlx::query_scalar!(
        "DELETE FROM tracks WHERE missing_since IS NOT NULL AND missing_since <= ?
           AND id NOT IN (SELECT value FROM json_each(?)) RETURNING album_id",
        before,
        found
    )
    .fetch_all(&mut *db)
    .await?;
    crate::write::invalidate_documents(db, &removed.iter().copied().collect()).await?;
    Ok(removed.len() as u64)
}

/// Finalize the music scan in the existing catalog transaction.
pub(crate) async fn finish(db: &mut SqliteConnection, scope: &crate::Scope) -> sqlx::Result<()> {
    if scope.is_full() {
        crate::sync::issues::expire_resolved(db, "music").await?;
    }
    drop_empty(db).await
}

/// Deletes the albums left without tracks and the folders left without albums, tracks or subfolders.
async fn drop_empty(db: &mut SqliteConnection) -> sqlx::Result<()> {
    sqlx::query!(
        "DELETE FROM albums
         WHERE NOT EXISTS (SELECT 1 FROM tracks WHERE tracks.album_id = albums.id)"
    )
    .execute(&mut *db)
    .await?;
    // A folder deleted can leave its parent empty.
    while sqlx::query!(
        "DELETE FROM folders
         WHERE NOT EXISTS (SELECT 1 FROM albums WHERE albums.folder_id = folders.id)
           AND NOT EXISTS (SELECT 1 FROM tracks WHERE tracks.folder_id = folders.id)
           AND NOT EXISTS (SELECT 1 FROM folders AS child WHERE child.parent_id = folders.id)"
    )
    .execute(&mut *db)
    .await?
    .rows_affected()
        > 0
    {}
    Ok(())
}

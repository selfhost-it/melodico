//! Missing tracks: marked with `missing_since`, hidden, and deleted after
//! `scan.missing_days` days (30 by default). Albums without tracks and folders without
//! anything go with them.

use sqlx::SqliteConnection;

/// The setting with the days a missing track is kept.
pub const MISSING_DAYS: &str = "scan.missing_days";
const DEFAULT_DAYS: i64 = 30;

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

/// The days a missing track is kept: the setting, or 30.
pub async fn missing_days(db: &mut SqliteConnection) -> sqlx::Result<i64> {
    let value = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", MISSING_DAYS)
        .fetch_optional(&mut *db)
        .await?;
    let Some(value) = value else {
        return Ok(DEFAULT_DAYS);
    };
    match value.trim().parse::<i64>() {
        Ok(days) if days >= 0 => Ok(days),
        _ => {
            tracing::warn!(setting = MISSING_DAYS, %value, "invalid setting: 30 days apply");
            Ok(DEFAULT_DAYS)
        }
    }
}

/// Deletes the tracks missing for more than `days` days, then the albums left without tracks
/// and the folders left without albums, tracks or subfolders. Returns the tracks deleted.
pub async fn purge(db: &mut SqliteConnection, days: i64, now: i64) -> sqlx::Result<u64> {
    let before = now - days * 86_400;
    let removed = sqlx::query!(
        "DELETE FROM tracks WHERE missing_since IS NOT NULL AND missing_since <= ?",
        before
    )
    .execute(&mut *db)
    .await?
    .rows_affected();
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
    Ok(removed)
}

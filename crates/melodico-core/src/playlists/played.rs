//! The last time a listener started each playlist in the web app.

use super::Error;
use crate::db::Db;

/// Record a start without changing the playlist. Check visibility in the write itself so
/// unsharing the playlist cannot race a separate permission check.
pub async fn played(db: &Db, user: i64, id: i64) -> Result<bool, Error> {
    let result = sqlx::query!(
        "INSERT INTO playlist_plays (user_id, playlist_id, played_at)
         SELECT ?1, id, unixepoch() FROM playlists
         WHERE id = ?2 AND (owner_id = ?1 OR shared = 1)
         ON CONFLICT (user_id, playlist_id) DO UPDATE SET played_at = excluded.played_at",
        user,
        id
    )
    .execute(db.write())
    .await?;
    Ok(result.rows_affected() != 0)
}

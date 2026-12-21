//! Plays: the web player and Subsonic `scrobble` record a listen here. Each play is one row
//! of `plays`; the triggers of migration `0004_user_data` keep `play_stats` in the same transaction.
//! See docs/library-api.md, "Plays".

use super::Error;
use crate::db::Db;

/// How much `listened_ms` may go past the duration of the track: tags round the duration, and a
/// transcode can run a little longer. A track of unknown duration (0) has no limit.
pub const LISTENED_MARGIN_MS: i64 = 30_000;
/// How far in the future `played_at` may be, in seconds: the clock of the client can run ahead.
pub const CLOCK_SKEW: i64 = 60;

/// Where a play comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Web,
    Subsonic,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Source::Web => "web",
            Source::Subsonic => "subsonic",
        }
    }
}

/// A play to record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Play<'a> {
    pub user: i64,
    pub track: i64,
    /// When the play started, in Unix seconds.
    pub played_at: i64,
    /// The time actually listened: seeks and pauses do not count.
    pub listened_ms: i64,
    pub source: Source,
    /// The client, such as "melodico web" or the name of a Subsonic app.
    pub client: Option<&'a str>,
}

/// The duration of the present track `track`, in milliseconds; [`Error::NotFound`] if the library
/// does not show it.
pub async fn duration(db: &Db, track: i64) -> Result<i64, Error> {
    sqlx::query_scalar!(
        r#"SELECT duration_ms AS "duration_ms!: i64" FROM tracks
           WHERE id = ? AND missing_since IS NULL"#,
        track
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)
}

/// Records `play` at `now` (Unix seconds): true if it is new, false if the same play (user, track,
/// `played_at`) is already there, so a client that sends it again counts it once. The same play
/// sent again keeps the longer `listened_ms`: the web player sends a play when it counts, then the
/// time listened after it.
pub async fn record(db: &Db, play: &Play<'_>, now: i64) -> Result<bool, Error> {
    if play.played_at > now.saturating_add(CLOCK_SKEW) {
        return Err(Error::Invalid("played_at is in the future"));
    }
    if play.listened_ms < 0 {
        return Err(Error::Invalid("listened_ms is negative"));
    }
    let duration = duration(db, play.track).await?;
    if duration > 0 && play.listened_ms > duration.saturating_add(LISTENED_MARGIN_MS) {
        return Err(Error::Invalid("listened_ms is longer than the track"));
    }
    let source = play.source.as_str();
    let inserted = sqlx::query!(
        "INSERT INTO plays (user_id, track_id, played_at, listened_ms, source, client)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6
         WHERE NOT EXISTS (
             SELECT 1 FROM plays WHERE track_id = ?2 AND user_id = ?1 AND played_at = ?3
         )",
        play.user,
        play.track,
        play.played_at,
        play.listened_ms,
        source,
        play.client
    )
    .execute(db.write())
    .await?;
    if inserted.rows_affected() == 1 {
        return Ok(true);
    }
    sqlx::query!(
        "UPDATE plays SET listened_ms = max(listened_ms, ?4)
         WHERE track_id = ?2 AND user_id = ?1 AND played_at = ?3",
        play.user,
        play.track,
        play.played_at,
        play.listened_ms
    )
    .execute(db.write())
    .await?;
    Ok(false)
}

/// Clear the totals first so `plays_uncount` has no last play to recompute per deletion.
pub async fn clear(db: &Db, user: i64) -> Result<(), Error> {
    let mut tx = db.begin_write().await?;
    sqlx::query!("DELETE FROM play_stats WHERE user_id = ?", user)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM plays WHERE user_id = ?", user)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM playlist_plays WHERE user_id = ?", user)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests;

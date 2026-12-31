//! The play queue of each user: the tracks in the order they play, the current one and the
//! position in it, kept on the server so the user finds it again on another device. The web player
//! saves it; the Subsonic `getPlayQueue` and `savePlayQueue` share it. See
//! docs/streaming.md, "Queue".

use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::library::Error;
use crate::library::tracks::{self, Track};
use crate::metrics::{MusicUpdate, metrics};

/// A queue as a client saves it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewQueue {
    /// The tracks in the order they play; a track can be there twice.
    pub track_ids: Vec<i64>,
    /// The current track in `track_ids`, from 0; 0 for an empty queue.
    pub current_index: i64,
    /// Milliseconds into the current track.
    pub position_ms: i64,
    /// A random number for this page. An app has none.
    pub client_id: Option<i64>,
    /// Increasing number of each save on this page, including beacons.
    pub sequence: Option<i64>,
    /// The page saves on its own: a track ended, a pause, a page hidden or closed. Ignored if the last
    /// change has a different `client_id`. Without it the user changed the queue, which always counts.
    #[serde(default)]
    pub automatic: bool,
}

/// The saved queue of a user, with the tracks still in the library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct SavedQueue {
    /// The tracks as the user sees them (`disabled` among them), in order. A track gone from the
    /// library is left out.
    pub tracks: Vec<Track>,
    /// The current track in `tracks`, from 0.
    pub current_index: i64,
    /// Milliseconds into the current track.
    pub position_ms: i64,
    /// When it was saved, Unix seconds; null for a queue never saved.
    pub updated_at: Option<i64>,
    /// The client that saved it: `melodico web` or the name of a Subsonic app.
    pub changed_by: Option<String>,
}

/// The queue of `user`: an empty one if never saved. When the current track is gone from the
/// library, the next one is current (else the last one), from its start.
pub async fn load(db: &Db, user: i64) -> Result<SavedQueue, Error> {
    let Some(row) = sqlx::query!(
        "SELECT track_ids, current_index, position_ms, updated_at, changed_by
         FROM play_queue WHERE user_id = ?",
        user
    )
    .fetch_optional(db.read())
    .await?
    else {
        return Ok(SavedQueue::default());
    };
    let ids: Vec<i64> = serde_json::from_str(&row.track_ids)
        .map_err(|e| Error::Internal(format!("queue of user {user}: {e}")))?;
    let found = tracks::by_ids(db, user, &ids).await?;
    let current = usize::try_from(row.current_index).unwrap_or(0);
    let (mut tracks, mut current_index, mut position_ms) = (Vec::new(), None, row.position_ms);
    for (i, id) in ids.iter().enumerate() {
        let track = found.get(id);
        if i == current && track.is_none() {
            position_ms = 0;
        }
        // The current track, or the first one after it still in the library.
        if i >= current && current_index.is_none() && track.is_some() {
            current_index = Some(tracks.len());
        }
        tracks.extend(track.cloned());
    }
    let current_index = current_index.unwrap_or(tracks.len().saturating_sub(1));
    Ok(SavedQueue {
        tracks,
        current_index: i64::try_from(current_index).unwrap_or(0),
        position_ms,
        updated_at: Some(row.updated_at),
        changed_by: Some(row.changed_by),
    })
}

/// Replaces the queue of `user`; `changed_by` names the client. An automatic save leaves the queue that
/// a newer choice or an app changed last as it is.
pub async fn save(db: &Db, user: i64, queue: &NewQueue, changed_by: &str) -> Result<(), Error> {
    let source = if queue.automatic {
        MusicUpdate::Progress
    } else {
        MusicUpdate::Queue
    };
    replace(db, user, queue, changed_by, source).await
}

/// Save a Subsonic queue. Its untrusted client name cannot select a metric label.
pub async fn save_from_app(
    db: &Db,
    user: i64,
    queue: &NewQueue,
    client: &str,
) -> Result<(), Error> {
    replace(db, user, queue, client, MusicUpdate::App).await
}

async fn replace(
    db: &Db,
    user: i64,
    queue: &NewQueue,
    changed_by: &str,
    source: MusicUpdate,
) -> Result<(), Error> {
    let write = metrics().music_sync(source);
    let len = i64::try_from(queue.track_ids.len()).unwrap_or(i64::MAX);
    if queue.current_index < 0 || (len > 0 && queue.current_index >= len) {
        return Err(Error::Invalid("current_index is not a track of the queue"));
    }
    if len == 0 && queue.current_index != 0 {
        return Err(Error::Invalid("an empty queue has current_index 0"));
    }
    if queue.position_ms < 0 {
        return Err(Error::Invalid("position_ms cannot be negative"));
    }
    let ids = serde_json::to_string(&queue.track_ids).expect("ids serialize");
    let mut tx = db.begin_write().await?;
    let client = queue.client_id.unwrap_or(-1);
    let sequence = queue.client_id.and(queue.sequence);
    let pages: Vec<(i64, Option<i64>)> = sqlx::query_as(
        "SELECT client_id,sequence FROM queue_save_order WHERE user_id=? ORDER BY rowid DESC",
    )
    .bind(user)
    .fetch_all(&mut *tx)
    .await?;
    if queue.automatic && pages.first().is_some_and(|page| page.0 != client) {
        write.ignored();
        return Ok(());
    }
    // A second choice or a closing beacon can arrive before an earlier PUT of the same page.
    if sequence.is_some()
        && pages
            .iter()
            .any(|page| page.0 == client && page.1 >= sequence)
    {
        write.ignored();
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO play_queue (user_id, track_ids, current_index, position_ms, updated_at,
                                 changed_by)
         VALUES (?, ?, ?, ?, unixepoch(), ?)
         ON CONFLICT (user_id) DO UPDATE SET
             track_ids = excluded.track_ids, current_index = excluded.current_index,
             position_ms = excluded.position_ms, updated_at = excluded.updated_at,
             changed_by = excluded.changed_by",
        user,
        ids,
        queue.current_index,
        queue.position_ms,
        changed_by
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT OR REPLACE INTO queue_save_order(user_id,client_id,sequence) VALUES(?,?,?)",
    )
    .bind(user)
    .bind(client)
    .bind(sequence)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM queue_save_order WHERE rowid IN (
         SELECT rowid FROM queue_save_order WHERE user_id=? ORDER BY rowid DESC LIMIT -1 OFFSET 8)",
    )
    .bind(user)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    write.accepted();
    Ok(())
}

#[cfg(test)]
mod tests;

//! The tracks of a manual playlist, at positions 0 to n - 1. Each change runs in one write
//! transaction: changes at the same time apply one after the other, the last one wins, and the
//! positions never have a gap or a double.

use sqlx::SqliteConnection;

use super::{Changed, Error, Owned, owned, touch};
use crate::db::Db;

/// The most tracks of a manual playlist: each page of it is read whole, so its size stays bounded.
pub const MAX_TRACKS: i64 = 10_000;

/// The playlist `id` of `user`, if manual, and how many tracks it has.
async fn manual(conn: &mut SqliteConnection, user: i64, id: i64) -> Result<(Owned, i64), Error> {
    let playlist = owned(conn, user, id).await?;
    if playlist.smart {
        return Err(Error::Invalid("a smart playlist chooses its own tracks"));
    }
    let len = sqlx::query_scalar!(
        "SELECT count(*) FROM playlist_tracks WHERE playlist_id = ?",
        id
    )
    .fetch_one(conn)
    .await?;
    Ok((playlist, len))
}

/// Adds `tracks`, in that order, to the playlist `id` of `user`: at `position` (0 to its length),
/// or at the end. A track may be there already. `NotFound` if a track is not in the library.
pub async fn add(
    db: &Db,
    user: i64,
    id: i64,
    tracks: &[i64],
    position: Option<i64>,
) -> Result<Changed, Error> {
    if tracks.is_empty() {
        return Err(Error::Invalid("give at least one track"));
    }
    let mut tx = db.begin_write().await?;
    let (playlist, len) = manual(&mut tx, user, id).await?;
    let at = position.unwrap_or(len);
    if !(0..=len).contains(&at) {
        return Err(Error::Invalid(
            "the position goes from 0 to the length of the playlist",
        ));
    }
    insert(&mut tx, id, at, tracks).await?;
    touch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Changed {
        id,
        shared: playlist.shared,
    })
}

/// Puts `tracks`, in that order, at the position `at` of the playlist `id`; those from `at` move
/// down. `NotFound` if a track is not in the library, `Invalid` past [`MAX_TRACKS`].
pub(super) async fn insert(
    conn: &mut SqliteConnection,
    id: i64,
    at: i64,
    tracks: &[i64],
) -> Result<(), Error> {
    let ids = serde_json::to_string(tracks).expect("ids serialize");
    let present = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!: i64" FROM json_each(?1) AS j
           WHERE EXISTS (SELECT 1 FROM tracks WHERE id = j.value AND missing_since IS NULL)"#,
        ids
    )
    .fetch_one(&mut *conn)
    .await?;
    let n = i64::try_from(tracks.len()).map_err(|_| Error::Invalid("too many tracks"))?;
    let len = sqlx::query_scalar!(
        "SELECT count(*) FROM playlist_tracks WHERE playlist_id = ?",
        id
    )
    .fetch_one(&mut *conn)
    .await?;
    if len + n > MAX_TRACKS {
        return Err(Error::Invalid("a playlist holds at most 10000 tracks"));
    }
    if usize::try_from(present).ok() != Some(tracks.len()) {
        return Err(Error::NotFound);
    }
    sqlx::query!(
        "UPDATE playlist_tracks SET position = position + ? WHERE playlist_id = ? AND position >= ?",
        n,
        id,
        at
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO playlist_tracks (playlist_id, position, track_id)
         SELECT ?1, ?2 + key, value FROM json_each(?3)",
        id,
        at,
        ids
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Puts `tracks`, in that order, in place of every track of the playlist `id` of `user`: none
/// empties it. `NotFound` if a track is not in the library.
pub async fn replace(db: &Db, user: i64, id: i64, tracks: &[i64]) -> Result<Changed, Error> {
    let mut tx = db.begin_write().await?;
    let (playlist, _) = manual(&mut tx, user, id).await?;
    sqlx::query!("DELETE FROM playlist_tracks WHERE playlist_id = ?", id)
        .execute(&mut *tx)
        .await?;
    insert(&mut tx, id, 0, tracks).await?;
    touch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Changed {
        id,
        shared: playlist.shared,
    })
}

/// Takes out of the playlist `id` of `user`, a manual one, the tracks at `positions` (each once,
/// whatever their order), then adds `tracks` at the end. `Invalid` if a position is out of
/// range, `NotFound` if a track is not in the library.
pub(super) async fn splice(
    conn: &mut SqliteConnection,
    user: i64,
    id: i64,
    positions: &[i64],
    tracks: &[i64],
) -> Result<(), Error> {
    let (_, len) = manual(conn, user, id).await?;
    let mut positions = positions.to_vec();
    positions.sort_unstable();
    positions.dedup();
    if positions.iter().any(|p| !(0..len).contains(p)) {
        return Err(Error::Invalid(
            "positions go from 0 to the length of the playlist - 1",
        ));
    }
    // The last first, so that the positions before it stay where they are.
    for position in positions.iter().rev() {
        take_out(conn, id, *position).await?;
    }
    let left = len - i64::try_from(positions.len()).unwrap_or(len);
    insert(conn, id, left, tracks).await
}

/// Deletes the track at `position` of the playlist `id`; those after it move up.
async fn take_out(conn: &mut SqliteConnection, id: i64, position: i64) -> Result<(), Error> {
    sqlx::query!(
        "DELETE FROM playlist_tracks WHERE playlist_id = ? AND position = ?",
        id,
        position
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "UPDATE playlist_tracks SET position = position - 1 WHERE playlist_id = ? AND position > ?",
        id,
        position
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Takes the track at `position` out of the playlist `id` of `user`; those after it move up.
/// `Invalid` if the position is out of range.
pub async fn remove(db: &Db, user: i64, id: i64, position: i64) -> Result<Changed, Error> {
    let mut tx = db.begin_write().await?;
    let (playlist, len) = manual(&mut tx, user, id).await?;
    if !(0..len).contains(&position) {
        return Err(Error::Invalid(
            "positions go from 0 to the length of the playlist - 1",
        ));
    }
    take_out(&mut tx, id, position).await?;
    touch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Changed {
        id,
        shared: playlist.shared,
    })
}

/// Moves the track at `from` to `to` in the playlist `id` of `user`; the tracks between shift
/// by one. "Sposta in cima" is `to` 0, "Sposta su" `from - 1`, "Sposta giù" `from + 1`.
pub async fn move_to(db: &Db, user: i64, id: i64, from: i64, to: i64) -> Result<Changed, Error> {
    let mut tx = db.begin_write().await?;
    let (playlist, len) = manual(&mut tx, user, id).await?;
    if !(0..len).contains(&from) || !(0..len).contains(&to) {
        return Err(Error::Invalid(
            "positions go from 0 to the length of the playlist - 1",
        ));
    }
    let moved = sqlx::query_scalar!(
        r#"SELECT id AS "id!" FROM playlist_tracks WHERE playlist_id = ? AND position = ?"#,
        id,
        from
    )
    .fetch_one(&mut *tx)
    .await?;
    // The tracks between move one place toward `from`.
    let (low, high, step) = if from < to {
        (from + 1, to, -1)
    } else {
        (to, from - 1, 1)
    };
    sqlx::query!(
        "UPDATE playlist_tracks SET position = position + ?
         WHERE playlist_id = ? AND position BETWEEN ? AND ?",
        step,
        id,
        low,
        high
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE playlist_tracks SET position = ? WHERE id = ?",
        to,
        moved
    )
    .execute(&mut *tx)
    .await?;
    touch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Changed {
        id,
        shared: playlist.shared,
    })
}

#[cfg(test)]
mod tests;

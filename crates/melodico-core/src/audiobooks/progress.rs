//! Book positions are absolute. Keep them across rescans, even when chapter rows are rebuilt.
use serde::Serialize;
use sqlx::SqliteConnection;

use crate::{db::Db, library::Error};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AudiobookProgress {
    pub chapter_idx: i64,
    pub position_ms: i64,
    pub started_at: i64,
    pub updated_at: i64,
    pub finished: bool,
}

pub(super) async fn locate(
    conn: &mut SqliteConnection,
    id: i64,
    position: i64,
    auto_finish: bool,
) -> Result<(i64, bool), Error> {
    let duration: i64 = sqlx::query_scalar(
        "SELECT duration_ms FROM audiobooks WHERE id=? AND missing_since IS NULL",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(Error::NotFound)?;
    if !(0..=duration).contains(&position) {
        return Err(Error::Invalid("position_ms is outside the book"));
    }
    let idx = sqlx::query_scalar(
        "SELECT idx FROM audiobook_chapters
         WHERE book_id=? AND start_ms<=? ORDER BY idx DESC LIMIT 1",
    )
    .bind(id)
    .bind(position)
    .fetch_optional(conn)
    .await?
    .ok_or(Error::NotFound)?;
    Ok((idx, is_finished(duration, position, auto_finish)))
}

fn is_finished(duration: i64, position: i64, auto_finish: bool) -> bool {
    const WINDOW_MS: i64 = 120_000;
    position == duration
        || (auto_finish && duration > WINDOW_MS && position > 0 && duration - position < WINDOW_MS)
}

/// Order of requests from one page. No device clocks or persistent browser identifiers.
#[derive(serde::Deserialize, utoipa::ToSchema)]
pub struct PlaybackOrder {
    client_id: i64,
    sequence: i64,
}

pub async fn save(
    db: &Db,
    user: i64,
    id: i64,
    position: i64,
    auto_finish: bool,
    order: Option<PlaybackOrder>,
) -> Result<AudiobookProgress, Error> {
    let mut tx = db.begin_write().await?;
    // A final keepalive request may reach the server before an earlier periodic save.
    // Compare under the writer lock. Other clients can always resume or rewind.
    if let Some(ref order) = order {
        let newer: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM audiobook_save_order
             WHERE user_id=? AND book_id=? AND client_id=? AND sequence>=?)",
        )
        .bind(user)
        .bind(id)
        .bind(order.client_id)
        .bind(order.sequence)
        .fetch_one(&mut *tx)
        .await?;
        if newer {
            // A different device may have advanced, rewound or cleared progress since then.
            let saved = sqlx::query_as(
                "SELECT p.chapter_idx,p.position_ms,p.started_at,p.updated_at,p.finished
                 FROM audiobook_progress p JOIN audiobooks b ON b.id=p.book_id
                 WHERE p.user_id=? AND p.book_id=? AND b.missing_since IS NULL",
            )
            .bind(user)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
            tx.commit().await?;
            return saved.ok_or(Error::NotFound);
        }
    }
    let result = write(&mut tx, user, id, position, auto_finish).await?;
    if let Some(order) = order {
        sqlx::query(
            "INSERT OR REPLACE INTO audiobook_save_order(user_id,book_id,client_id,sequence)
             VALUES(?,?,?,?)",
        )
        .bind(user)
        .bind(id)
        .bind(order.client_id)
        .bind(order.sequence)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM audiobook_save_order WHERE rowid IN (
             SELECT rowid FROM audiobook_save_order WHERE user_id=? AND book_id=?
             ORDER BY rowid DESC LIMIT -1 OFFSET 8)",
        )
        .bind(user)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(result)
}

pub(super) async fn write(
    conn: &mut SqliteConnection,
    user: i64,
    id: i64,
    position: i64,
    auto_finish: bool,
) -> Result<AudiobookProgress, Error> {
    let (idx, finished) = locate(conn, id, position, auto_finish).await?;
    // A replacement gets a fresh rowid so 'recent' orders even writes within one second.
    Ok(sqlx::query_as(
        "INSERT OR REPLACE INTO audiobook_progress
        (user_id,book_id,chapter_idx,position_ms,finished,started_at)
        VALUES(?,?,?,?,?,coalesce((SELECT started_at FROM audiobook_progress
            WHERE user_id=? AND book_id=? AND ?>0 AND finished=0),unixepoch()))
        RETURNING chapter_idx,position_ms,started_at,updated_at,finished",
    )
    .bind(user)
    .bind(id)
    .bind(idx)
    .bind(position)
    .bind(finished)
    .bind(user)
    .bind(id)
    .bind(position)
    .fetch_one(conn)
    .await?)
}

/// Leave save order intact so an older retry cannot undo the reset.
pub async fn clear(db: &Db, user: i64, id: i64) -> Result<(), Error> {
    let mut tx = db.begin_write().await?;
    super::available(&mut tx, id).await?;
    sqlx::query("DELETE FROM audiobook_progress WHERE user_id=? AND book_id=?")
        .bind(user)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests;

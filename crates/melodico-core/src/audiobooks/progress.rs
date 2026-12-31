//! Book positions are absolute. Keep them across rescans, even when chapter rows are rebuilt.
//! A book that lost files can end before a saved position: every reader limits it to the
//! duration, and the row keeps it for when the files come back.
use crate::metrics::Sql;
use crate::metrics::{
    book_progress::{Operation, Outcome},
    metrics,
};
use serde::Serialize;
use sqlx::SqliteConnection;
use std::time::Instant;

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

/// Automatic completion takes the last two minutes of a longer book as its end.
pub const FINISH_WINDOW_MS: i64 = 120_000;

fn is_finished(duration: i64, position: i64, auto_finish: bool) -> bool {
    position == duration
        || (auto_finish
            && duration > FINISH_WINDOW_MS
            && position > 0
            && duration - position < FINISH_WINDOW_MS)
}

/// Order of requests from one page. No device clocks or persistent browser identifiers.
#[derive(serde::Deserialize, utoipa::ToSchema)]
pub struct PlaybackOrder {
    client_id: i64,
    sequence: i64,
    /// The page saves on its own: a timer, a pause, a page hidden or closed. Ignored if the last
    /// change came from another device. Without it the user chose the point, which always counts.
    #[serde(default)]
    automatic: bool,
}

/// Takes the place of the page for a change that has none: a save without order, an app, a reset.
pub(super) const NO_PAGE: PlaybackOrder = PlaybackOrder {
    client_id: -1,
    sequence: 0,
    automatic: false,
};

#[derive(serde::Deserialize, utoipa::ToSchema)]
pub struct AudiobookPosition {
    /// Absolute book position. The end always finishes the book. Automatic completion also applies
    /// to positive positions with less than two minutes left in books longer than two minutes.
    position_ms: i64,
    /// The same point in the file that plays, used instead of `position_ms` while the book has that
    /// file: a scan during playback can add or remove files before it, which moves every position.
    file: Option<AudiobookFilePosition>,
    /// Optional per-page ordering for concurrent or retried requests.
    order: Option<PlaybackOrder>,
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
pub struct AudiobookFilePosition {
    id: i64,
    position_ms: i64,
}

/// The point in the book as it is now: `position_ms` as sent if the file is gone, or ends sooner.
async fn place(
    conn: &mut SqliteConnection,
    id: i64,
    at: &AudiobookPosition,
    outcome: &mut Outcome,
) -> Result<i64, Error> {
    let Some(file) = &at.file else {
        return Ok(at.position_ms);
    };
    let place = sqlx::query_scalar(
        "SELECT c.start_ms-c.file_offset_ms+?3 FROM audiobook_files f
         JOIN audiobook_chapters c ON c.book_id=f.book_id AND c.file_id=f.id
         WHERE f.book_id=?1 AND f.id=?2 AND ?3 BETWEEN 0 AND f.duration_ms ORDER BY c.idx LIMIT 1",
    )
    .bind(id)
    .bind(file.id)
    .bind(file.position_ms)
    .fetch_optional(conn)
    .await?;
    Ok(place.unwrap_or_else(|| {
        *outcome = Outcome::FileFallback;
        at.position_ms
    }))
}

/// None for an automatic save that comes after a change made on another device.
pub async fn save(
    db: &Db,
    user: i64,
    id: i64,
    at: &AudiobookPosition,
    auto_finish: bool,
) -> Result<Option<AudiobookProgress>, Error> {
    let start = Instant::now();
    let mut op = if at.order.as_ref().is_some_and(|order| order.automatic) {
        Operation::Auto
    } else {
        Operation::Explicit
    };
    let mut outcome = Outcome::Accepted;
    let result = save_ordered(db, user, id, at, auto_finish, &mut outcome).await;
    if result.is_err() && !matches!(outcome, Outcome::Stale) {
        outcome = Outcome::from_result(&result);
    } else if matches!(outcome, Outcome::Accepted)
        && matches!(&result,Ok(Some(saved)) if saved.finished)
    {
        op = Operation::Finish;
    }
    metrics().book_progress(op, outcome, start.elapsed());
    result
}

async fn save_ordered(
    db: &Db,
    user: i64,
    id: i64,
    at: &AudiobookPosition,
    auto_finish: bool,
    outcome: &mut Outcome,
) -> Result<Option<AudiobookProgress>, Error> {
    let _operation = Sql::Progress.operation();
    // Under the writer lock, so neither another save nor a scan comes in between.
    let mut tx = db.begin_write().await?;
    // The user can always resume or rewind on any device.
    if let Some(order) = &at.order {
        let pages: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT client_id,sequence FROM audiobook_save_order
             WHERE user_id=? AND book_id=? ORDER BY rowid DESC",
        )
        .bind(user)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        // A page that wakes up, or plays on, does not take the book back from the last device used.
        if order.automatic && pages.first().is_some_and(|last| last.0 != order.client_id) {
            *outcome = Outcome::OtherDevice;
            return Ok(None);
        }
        // A final keepalive request may reach the server before an earlier periodic save.
        if pages
            .iter()
            .any(|page| page.0 == order.client_id && page.1 >= order.sequence)
        {
            // A different device may have advanced, rewound or cleared progress since then.
            let saved = sqlx::query_as(
                "SELECT p.chapter_idx,min(p.position_ms,b.duration_ms) AS position_ms,
                        p.started_at,p.updated_at,p.finished
                 FROM audiobook_progress p JOIN audiobooks b ON b.id=p.book_id
                 WHERE p.user_id=? AND p.book_id=? AND b.missing_since IS NULL",
            )
            .bind(user)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
            tx.commit().await?;
            *outcome = Outcome::Stale;
            return saved.map(Some).ok_or(Error::NotFound);
        }
    }
    let position = place(&mut tx, id, at, outcome).await?;
    let result = write(&mut tx, user, id, position, auto_finish).await?;
    changed_by(&mut tx, user, id, at.order.as_ref().unwrap_or(&NO_PAGE)).await?;
    tx.commit().await?;
    Ok(Some(result))
}

/// The page that changed the book last has the newest row. A replacement gets a fresh rowid.
pub(super) async fn changed_by(
    conn: &mut SqliteConnection,
    user: i64,
    id: i64,
    page: &PlaybackOrder,
) -> Result<(), Error> {
    sqlx::query(
        "INSERT OR REPLACE INTO audiobook_save_order(user_id,book_id,client_id,sequence)
         VALUES(?,?,?,?)",
    )
    .bind(user)
    .bind(id)
    .bind(page.client_id)
    .bind(page.sequence)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM audiobook_save_order WHERE rowid IN (
         SELECT rowid FROM audiobook_save_order WHERE user_id=? AND book_id=?
         ORDER BY rowid DESC LIMIT -1 OFFSET 8)",
    )
    .bind(user)
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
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
    // A position in missing files reads as the end of the book: a save of that end keeps it.
    Ok(Sql::Progress
        .query(
            sqlx::query_as(
                "INSERT OR REPLACE INTO audiobook_progress
        (user_id,book_id,chapter_idx,position_ms,finished,started_at)
        VALUES(?1,?2,?3,max(?4,coalesce((SELECT p.position_ms FROM audiobook_progress p
            JOIN audiobooks b ON b.id=p.book_id
            WHERE p.user_id=?1 AND p.book_id=?2 AND b.duration_ms=?4),0)),
            ?5,coalesce((SELECT started_at FROM audiobook_progress
            WHERE user_id=?1 AND book_id=?2 AND ?4>0 AND finished=0),unixepoch()))
        RETURNING chapter_idx,
            min(position_ms,(SELECT duration_ms FROM audiobooks WHERE id=book_id)) AS position_ms,
            started_at,updated_at,finished",
            )
            .bind(user)
            .bind(id)
            .bind(idx)
            .bind(position)
            .bind(finished)
            .fetch_one(conn),
        )
        .await?)
}

/// Leave save order intact so an older retry cannot undo the reset, nor can a page still playing.
pub async fn clear(db: &Db, user: i64, id: i64) -> Result<(), Error> {
    let mut tx = db.begin_write().await?;
    super::available(&mut tx, id).await?;
    sqlx::query("DELETE FROM audiobook_progress WHERE user_id=? AND book_id=?")
        .bind(user)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    changed_by(&mut tx, user, id, &NO_PAGE).await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests;

//! Private notes anchored to the book timeline. They never move the resume position.
use super::progress;
use crate::{db::Db, library::Error};

#[derive(serde::Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AudiobookBookmark {
    pub id: i64,
    pub position_ms: i64,
    pub chapter_idx: i64,
    pub note: Option<String>,
    pub created_at: i64,
}

#[derive(serde::Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RecentAudiobookBookmark {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub bookmark: AudiobookBookmark,
    pub book_id: i64,
    pub book_title: String,
}

/// The library preview spans all available books. Break ties within one second by insertion order.
pub async fn recent(db: &Db, user: i64) -> Result<Vec<RecentAudiobookBookmark>, Error> {
    Ok(sqlx::query_as(
        "SELECT m.id,min(m.position_ms,b.duration_ms) AS position_ms,m.chapter_idx,m.note,
                m.created_at,m.book_id,b.title AS book_title
         FROM audiobook_bookmarks m JOIN audiobooks b ON b.id=m.book_id
         WHERE m.user_id=? AND b.missing_since IS NULL
         ORDER BY m.created_at DESC,m.id DESC LIMIT 6",
    )
    .bind(user)
    .fetch_all(db.read())
    .await?)
}

fn clean(note: Option<&str>) -> Option<&str> {
    note.map(str::trim).filter(|s| !s.is_empty())
}

pub async fn list(db: &Db, user: i64, book: i64) -> Result<Vec<AudiobookBookmark>, Error> {
    let mut tx = db.read().begin().await?;
    sqlx::query("SELECT 1 FROM audiobooks WHERE id=? AND missing_since IS NULL")
        .bind(book)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(sqlx::query_as(
        "SELECT m.id,min(m.position_ms,b.duration_ms) AS position_ms,m.chapter_idx,m.note,m.created_at
         FROM audiobook_bookmarks m JOIN audiobooks b ON b.id=m.book_id
         WHERE m.user_id=? AND m.book_id=? ORDER BY m.position_ms,m.id",
    )
    .bind(user)
    .bind(book)
    .fetch_all(&mut *tx)
    .await?)
}

pub async fn create(
    db: &Db,
    user: i64,
    book: i64,
    position: i64,
    note: Option<&str>,
) -> Result<AudiobookBookmark, Error> {
    let mut tx = db.begin_write().await?;
    let (idx, _) = progress::locate(&mut tx, book, position, false).await?;
    let bookmark = sqlx::query_as(
        "INSERT INTO audiobook_bookmarks(user_id,book_id,position_ms,chapter_idx,note)
         VALUES(?,?,?,?,?) RETURNING id,position_ms,chapter_idx,note,created_at",
    )
    .bind(user)
    .bind(book)
    .bind(position)
    .bind(idx)
    .bind(clean(note))
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(bookmark)
}

pub async fn edit(
    db: &Db,
    user: i64,
    book: i64,
    id: i64,
    note: Option<&str>,
) -> Result<AudiobookBookmark, Error> {
    sqlx::query_as(
        "UPDATE audiobook_bookmarks SET note=? WHERE id=? AND user_id=? AND book_id=?
         AND EXISTS (SELECT 1 FROM audiobooks WHERE id=book_id AND missing_since IS NULL)
         RETURNING id,min(position_ms,(SELECT duration_ms FROM audiobooks WHERE id=book_id))
                   AS position_ms,chapter_idx,note,created_at",
    )
    .bind(clean(note))
    .bind(id)
    .bind(user)
    .bind(book)
    .fetch_optional(db.write())
    .await?
    .ok_or(Error::NotFound)
}

pub async fn delete(db: &Db, user: i64, book: i64, id: i64) -> Result<(), Error> {
    let result = sqlx::query(
        "DELETE FROM audiobook_bookmarks WHERE id=? AND user_id=? AND book_id=?
         AND EXISTS (SELECT 1 FROM audiobooks WHERE id=book_id AND missing_since IS NULL)",
    )
    .bind(id)
    .bind(user)
    .bind(book)
    .execute(db.write())
    .await?;
    if result.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

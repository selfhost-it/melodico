//! File-oriented views of books for Subsonic. An app bookmark is the one resume
//! position of a book, expressed relative to the file containing that position.

use sqlx::{FromRow, QueryBuilder, Sqlite};

use super::progress;
use crate::{db::Db, library::Error};

#[derive(FromRow)]
pub struct Album {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub author_id: i64,
    pub added_at: i64,
    pub duration_ms: i64,
    pub count: i64,
    pub cover: bool,
    pub genre: Option<String>,
    pub year: Option<i64>,
}

/// Group books by first author. The oldest present id identifies a group while browsing.
pub async fn albums(db: &Db, group_member: Option<i64>) -> Result<Vec<Album>, Error> {
    Ok(sqlx::query_as(
        "WITH books AS (
            SELECT id,title,coalesce(json_extract(authors,'$[0]'),title) AS author,
                   added_at,duration_ms,coalesce(json_extract(override_values,'$.cover_hash'),cover_hash) IS NOT NULL AS cover,genre,year
            FROM audiobooks WHERE missing_since IS NULL)
         SELECT books.*,min(id) OVER (PARTITION BY author) AS author_id,
                (SELECT count(*) FROM audiobook_files WHERE book_id=books.id) AS count
         FROM books WHERE ? IS NULL OR author=(SELECT author FROM books WHERE id=?)
         ORDER BY author COLLATE NOCASE,author,title COLLATE NOCASE,id",
    )
    .bind(group_member)
    .bind(group_member)
    .fetch_all(db.read())
    .await?)
}

#[derive(FromRow)]
pub struct Song {
    pub id: i64,
    pub book_id: i64,
    pub album: String,
    pub title: String,
    pub author: String,
    pub path: String,
    pub ord: i64,
    pub duration_ms: i64,
    pub added_at: i64,
    pub cover: bool,
    pub position: Option<i64>,
    pub started_at: Option<i64>,
    pub updated_at: Option<i64>,
}

pub enum Selection<'a> {
    Book(i64),
    File(i64),
    Bookmarks,
    Search {
        query: &'a str,
        limit: i64,
        offset: i64,
    },
}

pub async fn songs(db: &Db, user: i64, selection: Selection<'_>) -> Result<Vec<Song>, Error> {
    // A folder may hold multiple chaptered files. The first chapter of a
    // volume is identified by its file, independently of the volume number.
    let mut sql = QueryBuilder::<Sqlite>::new(
        "SELECT f.id,f.book_id,b.title AS album,
            CASE WHEN b.kind='m4b' THEN b.title ELSE first.title END AS title,
            coalesce(json_extract(b.authors,'$[0]'),b.title) AS author,
            f.path,f.ord,f.duration_ms,b.added_at,coalesce(json_extract(b.override_values,'$.cover_hash'),b.cover_hash) IS NOT NULL AS cover,
            CASE WHEN current.file_id=f.id
                THEN min(p.position_ms,b.duration_ms)-current.start_ms+current.file_offset_ms
                END AS position,
            p.started_at,p.updated_at
         FROM audiobook_files f JOIN audiobooks b ON b.id=f.book_id
         JOIN audiobook_chapters first ON first.book_id=f.book_id AND first.idx=(
                SELECT min(c.idx) FROM audiobook_chapters c WHERE c.book_id=f.book_id AND c.file_id=f.id)
         LEFT JOIN audiobook_progress p ON p.book_id=b.id AND p.user_id=",
    );
    sql.push_bind(user).push(
        " LEFT JOIN audiobook_chapters current ON current.book_id=b.id AND current.idx=p.chapter_idx
          WHERE b.missing_since IS NULL"
    );
    match selection {
        Selection::Book(id) => {
            sql.push(" AND b.id=").push_bind(id).push(" ORDER BY f.ord");
        }
        Selection::File(id) => {
            sql.push(" AND f.id=").push_bind(id);
        }
        Selection::Bookmarks => {
            sql.push(" AND current.file_id=f.id ORDER BY p.updated_at DESC,p.rowid DESC");
        }
        Selection::Search {
            query,
            limit,
            offset,
        } => {
            if !query.is_empty() {
                sql.push(" AND (b.title || ' ' || b.authors || ' ' || b.narrators || ' ' || first.title) REGEXP ")
                    .push_bind(super::search_pattern(query));
            }
            sql.push(" ORDER BY b.id,f.ord LIMIT ")
                .push_bind(limit)
                .push(" OFFSET ")
                .push_bind(offset);
        }
    }
    Ok(sql.build_query_as().fetch_all(db.read()).await?)
}

/// Update under the writer lock so a concurrent rescan cannot change the file mapping.
pub async fn bookmark(db: &Db, user: i64, file: i64, position: Option<i64>) -> Result<(), Error> {
    use crate::metrics::{
        bookmarks::{Operation, Outcome},
        delivery::Api,
        metrics,
    };
    let op = if position.is_some() {
        Operation::Create
    } else {
        Operation::Delete
    };
    let start = std::time::Instant::now();
    let result = apply_bookmark(db, user, file, position).await;
    let outcome = if matches!(result, Ok(false)) {
        Outcome::Conflict
    } else {
        Outcome::from_result(&result)
    };
    metrics().bookmark(Api::Subsonic, op, outcome, start.elapsed());
    result.map(|_| ())
}

/// False when a protected or more recent position takes precedence.
async fn apply_bookmark(
    db: &Db,
    user: i64,
    file: i64,
    position: Option<i64>,
) -> Result<bool, Error> {
    let auto_finish = if position.is_some() {
        crate::prefs::load(db, user)
            .await?
            .ok_or(Error::NotFound)?
            .book_auto_finish
    } else {
        false
    };
    let mut tx = db.begin_write().await?;
    let (book, end, kept, duration, start, present): (i64, i64, bool, i64, i64,bool) = sqlx::query_as(
        "SELECT b.id,b.duration_ms,
            coalesce(p.position_ms>b.duration_ms OR (p.position_ms=b.duration_ms AND NOT p.finished),0),
            f.duration_ms,c.start_ms-c.file_offset_ms,p.book_id IS NOT NULL
         FROM audiobook_files f JOIN audiobooks b ON b.id=f.book_id
         JOIN audiobook_chapters c ON c.book_id=b.id AND c.file_id=f.id
         LEFT JOIN audiobook_progress p ON p.book_id=b.id AND p.user_id=?
         WHERE f.id=? AND b.missing_since IS NULL ORDER BY c.idx LIMIT 1",
    )
    .bind(user)
    .bind(file)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    // A position in missing files reaches the apps as the end of the book. An app that opens it
    // has nothing left to play, and deletes it or saves it again on its own: such a row is kept.
    if kept && position.is_none_or(|at| at <= duration && start + at == end) {
        return Ok(false);
    }
    if let Some(position) = position {
        let outside = Error::Invalid("position is outside the file");
        if !(0..=duration).contains(&position) {
            return Err(outside);
        }
        let at = start.checked_add(position).ok_or(outside)?;
        progress::write(&mut tx, user, book, at, auto_finish).await?;
    } else {
        // A delayed delete for the previous file must not erase a later resume point.
        let deleted = sqlx::query(
            "DELETE FROM audiobook_progress WHERE user_id=? AND book_id=? AND chapter_idx IN
             (SELECT idx FROM audiobook_chapters WHERE book_id=? AND file_id=?)",
        )
        .bind(user)
        .bind(book)
        .bind(book)
        .bind(file)
        .execute(&mut *tx)
        .await?;
        if deleted.rows_affected() == 0 {
            return Ok(!present);
        }
    }
    // The app is the last device used: a page still playing does not save over it on its own.
    progress::changed_by(&mut tx, user, book, &progress::NO_PAGE).await?;
    tx.commit().await?;
    Ok(true)
}

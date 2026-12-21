//! Audiobook catalogue. Only the media handlers ever need a complete file reference.

pub mod authors;
pub mod bookmarks;
pub mod favorites;
mod progress;
pub mod ratings;
pub mod subsonic;
pub use progress::{AudiobookProgress, PlaybackOrder, clear, save};

use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use sqlx::{QueryBuilder, Row, Sqlite, sqlite::SqliteRow};
use utoipa::ToSchema;

use crate::color;
use crate::db::Db;
use crate::library::Error;

#[derive(Clone, Copy, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AudiobookStatus {
    NotStarted,
    InProgress,
    Finished,
}

#[derive(Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AudiobookSort {
    #[default]
    Title,
    Author,
    Recent,
    Added,
    Duration,
}

#[derive(Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AudiobookQuery {
    #[param(inline)]
    pub status: Option<AudiobookStatus>,
    #[param(inline)]
    pub sort: Option<AudiobookSort>,
    pub q: Option<String>,
    pub narrator: Option<String>,
    pub limit: Option<u16>,
    pub offset: Option<u32>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AudiobookKind {
    M4b,
    Files,
}

#[derive(Serialize, ToSchema)]
pub struct Audiobook {
    pub id: i64,
    pub title: String,
    pub authors: Vec<String>,
    /// Author IDs in the same order as `authors`.
    pub author_ids: Vec<i64>,
    pub narrators: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    pub year: Option<i64>,
    pub genre: Option<String>,
    pub description: Option<String>,
    pub cover_hash: Option<String>,
    /// The cover's dominant color as #rrggbb.
    pub dominant_color: Option<String>,
    /// The dominant color darkened as needed for light text.
    pub ambient_color: Option<String>,
    pub format_summary: Option<String>,
    pub kind: AudiobookKind,
    pub added_at: i64,
    pub duration_ms: i64,
    pub chapter_count: i64,
    pub favorite: bool,
    pub rating: Option<i64>,
    pub status: AudiobookStatus,
    pub progress: Option<AudiobookProgress>,
}

#[derive(Serialize, ToSchema)]
pub struct AudiobookPage {
    pub items: Vec<Audiobook>,
    pub total: i64,
}

fn book(row: &SqliteRow) -> Result<Audiobook, Error> {
    let progress = if row.try_get::<Option<i64>, _>("position_ms")?.is_some() {
        Some(sqlx::FromRow::from_row(row)?)
    } else {
        None
    };
    let status = match progress {
        None => AudiobookStatus::NotStarted,
        Some(AudiobookProgress { finished: true, .. }) => AudiobookStatus::Finished,
        Some(_) => AudiobookStatus::InProgress,
    };
    let dominant_color: Option<String> = row.try_get("dominant_color")?;
    Ok(Audiobook {
        id: row.try_get("id")?,
        title: row.try_get("title")?,
        authors: serde_json::from_str(row.try_get("authors")?).unwrap_or_default(),
        author_ids: serde_json::from_str(row.try_get("author_ids")?).unwrap_or_default(),
        narrators: serde_json::from_str(row.try_get("narrators")?).unwrap_or_default(),
        series: row.try_get("series")?,
        series_index: row.try_get("series_index")?,
        year: row.try_get("year")?,
        genre: row.try_get("genre")?,
        description: row.try_get("description")?,
        cover_hash: row.try_get("cover_hash")?,
        ambient_color: dominant_color.as_deref().and_then(color::ambient_hex),
        dominant_color,
        format_summary: row.try_get("format_summary")?,
        kind: match row.try_get("kind")? {
            "m4b" => AudiobookKind::M4b,
            _ => AudiobookKind::Files,
        },
        added_at: row.try_get("added_at")?,
        duration_ms: row.try_get("duration_ms")?,
        chapter_count: row.try_get("chapter_count")?,
        favorite: row.try_get("favorite")?,
        rating: row.try_get("rating")?,
        status,
        progress,
    })
}

const COLUMNS: &str = "SELECT b.id,b.title,b.authors,b.narrators,b.series,b.series_index,
    b.year,b.genre,b.description,
    coalesce(json_extract(b.override_values,'$.cover_hash'),b.cover_hash) AS cover_hash,
    CASE WHEN json_extract(b.override_values,'$.cover_hash') IS NOT NULL
         THEN json_extract(b.override_values,'$.dominant_color')
         ELSE b.dominant_color END AS dominant_color,
    b.format_summary,b.kind,b.added_at,b.duration_ms,
    (SELECT json_group_array(a.id ORDER BY j.key) FROM json_each(b.authors) AS j
     JOIN audiobook_authors AS a ON a.name = j.value) AS author_ids,
    (SELECT count(*) FROM audiobook_chapters c WHERE c.book_id=b.id) AS chapter_count,
    p.chapter_idx,p.position_ms,p.started_at,p.updated_at,p.finished";

// SQLite lower() is ASCII only. The pattern is literal, compiled once per query
// by SQLx, so Unicode matching still takes place before pagination and counts.
fn search_pattern(text: &str) -> String {
    format!("(?i){}", regex::escape(text))
}

fn cards(user: i64) -> QueryBuilder<Sqlite> {
    let mut sql = QueryBuilder::new(COLUMNS);
    sql.push(", EXISTS(SELECT 1 FROM audiobook_favorites f WHERE f.book_id=b.id AND f.user_id=")
        .push_bind(user)
        .push(") AS favorite")
        .push(", (SELECT r.rating FROM audiobook_ratings r WHERE r.book_id=b.id AND r.user_id=")
        .push_bind(user)
        .push(") AS rating");
    sql
}

fn select(
    mut sql: QueryBuilder<Sqlite>,
    user: i64,
    query: &AudiobookQuery,
) -> QueryBuilder<Sqlite> {
    sql.push(" FROM audiobooks b LEFT JOIN audiobook_progress p ON p.book_id=b.id AND p.user_id=")
        .push_bind(user)
        .push(" WHERE b.missing_since IS NULL");
    if let Some(status) = query.status {
        sql.push(match status {
            AudiobookStatus::NotStarted => " AND p.book_id IS NULL",
            AudiobookStatus::InProgress => " AND p.finished=0",
            AudiobookStatus::Finished => " AND p.finished=1",
        });
    }
    if let Some(q) = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        sql.push(
            " AND (b.title || ' ' || b.authors || ' ' || b.narrators ||
            ' ' || coalesce(b.series,'') || ' ' || coalesce(b.genre,'')) REGEXP ",
        )
        .push_bind(search_pattern(q));
    }
    if let Some(name) = &query.narrator {
        sql.push(" AND EXISTS (SELECT 1 FROM json_each(b.narrators) WHERE value=")
            .push_bind(name.clone())
            .push(")");
    }
    sql
}

pub async fn list(db: &Db, user: i64, query: &AudiobookQuery) -> Result<AudiobookPage, Error> {
    let limit = query.limit.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(Error::Invalid("limit must be between 1 and 200"));
    }
    let mut tx = db.read().begin().await?;
    let total = select(QueryBuilder::new("SELECT count(*)"), user, query)
        .build_query_scalar()
        .fetch_one(&mut *tx)
        .await?;
    let mut sql = select(cards(user), user, query);
    sql.push(" ORDER BY ")
        .push(match query.sort.unwrap_or_default() {
            AudiobookSort::Title => "b.title COLLATE NOCASE",
            AudiobookSort::Author => {
                "json_extract(b.authors,'$[0]') COLLATE NOCASE,b.title COLLATE NOCASE"
            }
            AudiobookSort::Recent => "p.updated_at DESC,p.rowid DESC",
            AudiobookSort::Added => "b.added_at DESC",
            AudiobookSort::Duration => "b.duration_ms DESC",
        })
        .push(",b.id LIMIT ")
        .push_bind(i64::from(limit))
        .push(" OFFSET ")
        .push_bind(i64::from(query.offset.unwrap_or_default()));
    let rows = sql.build().fetch_all(&mut *tx).await?;
    let items = rows.iter().map(book).collect::<Result<_, _>>()?;
    Ok(AudiobookPage { items, total })
}

#[derive(Serialize, ToSchema)]
pub struct AudiobookDetail {
    pub import: Option<AudiobookImport>,
    pub book: Audiobook,
    /// Relative to the audiobook root. Empty for the root itself.
    pub folder: String,
    pub files: Vec<AudiobookFile>,
    pub chapters: Vec<AudiobookChapter>,
}

#[derive(Serialize, ToSchema)]
pub struct AudiobookFile {
    /// Relative source for streaming a download from this catalogue snapshot.
    #[serde(skip)]
    pub path: String,
    pub id: i64,
    pub ord: i64,
    pub name: String,
    pub duration_ms: i64,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct AudiobookChapter {
    pub idx: i64,
    pub title: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub file_id: i64,
    pub file_offset_ms: i64,
}

pub async fn detail(db: &Db, user: i64, id: i64) -> Result<AudiobookDetail, Error> {
    let mut tx = db.read().begin().await?;
    let row = select(cards(user), user, &AudiobookQuery::default())
        .push(" AND b.id=")
        .push_bind(id)
        .build()
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    let book = book(&row)?;
    let rows = sqlx::query!(
        "SELECT id,ord,path,duration_ms FROM audiobook_files WHERE book_id=? ORDER BY ord",
        id
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut files = Vec::new();
    let mut folder = String::new();
    for row in rows {
        let path = Path::new(&row.path);
        if !path.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(Error::NotFound);
        }
        if files.is_empty() {
            path.parent()
                .and_then(Path::to_str)
                .ok_or(Error::NotFound)?
                .clone_into(&mut folder);
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(Error::NotFound)?
            .to_owned();
        files.push(AudiobookFile {
            path: row.path,
            id: row.id,
            ord: row.ord,
            name,
            duration_ms: row.duration_ms,
        });
    }
    let chapters = sqlx::query_as::<_, AudiobookChapter>(
        "SELECT idx,title,start_ms,end_ms,file_id,file_offset_ms
         FROM audiobook_chapters WHERE book_id=? ORDER BY idx",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let import = sqlx::query_as(
        "SELECT w.provider,w.provider_id AS work_id,w.title AS work_title,e.provider_id AS edition_id,
                i.mode,i.use_cover,i.imported_at,w.fetched_at,
                json_extract(b.override_values,'$.cover_hash') IS NOT NULL AS cover_imported
         FROM audiobook_imports i JOIN book_works w ON w.id=i.work_id
         JOIN audiobooks b ON b.id=i.book_id
         LEFT JOIN book_editions e ON e.id=i.edition_id WHERE i.book_id=?"
    ).bind(id).fetch_optional(&mut *tx).await?;
    Ok(AudiobookDetail {
        import,
        book,
        folder,
        files,
        chapters,
    })
}

pub async fn file(
    db: &Db,
    book: Option<i64>,
    file: i64,
) -> Result<(String, i64, Option<String>), Error> {
    sqlx::query_as(
        "SELECT f.path,f.duration_ms,f.codec FROM audiobook_files f JOIN audiobooks b ON b.id=f.book_id
        WHERE f.id=? AND b.missing_since IS NULL AND (? IS NULL OR b.id=?)",
    )
    .bind(file)
    .bind(book)
    .bind(book)
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)
}

pub async fn cover(db: &Db, id: i64) -> Result<(String, String, String), Error> {
    sqlx::query_as(
        "SELECT source,ref,hash FROM (
            SELECT CASE WHEN json_extract(override_values,'$.cover_hash') IS NOT NULL
                        THEN 'openlibrary' ELSE cover_source END AS source,
                   CASE WHEN json_extract(override_values,'$.cover_hash') IS NOT NULL
                        THEN json_extract(override_values,'$.cover_ref') ELSE cover_ref END AS ref,
                   coalesce(json_extract(override_values,'$.cover_hash'),cover_hash) AS hash
            FROM audiobooks WHERE id=? AND missing_since IS NULL
        ) WHERE ref IS NOT NULL AND hash IS NOT NULL",
    )
    .bind(id)
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct AudiobookImport {
    pub provider: String,
    pub work_id: String,
    pub work_title: String,
    pub edition_id: Option<String>,
    pub mode: String,
    pub use_cover: bool,
    /// True when the current cover came from the import, even if a file cover also exists.
    pub cover_imported: bool,
    pub imported_at: i64,
    pub fetched_at: i64,
}

async fn available(conn: &mut sqlx::SqliteConnection, id: i64) -> Result<(), Error> {
    sqlx::query("SELECT 1 FROM audiobooks WHERE id=? AND missing_since IS NULL")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(())
}

#[cfg(test)]
mod tests;

mod files;
pub(crate) use files::project_timeline;

use std::collections::HashMap;

use sqlx::SqliteConnection;

use super::{Book, identity};

pub(super) struct Stored {
    pub id: i64,
    pub folder: String,
    pub present: bool,
    pub title: String,
    pub authors: String,
    pub duration_ms: i64,
    pub files: Vec<StoredFile>,
}

#[derive(sqlx::FromRow)]
pub(super) struct StoredFile {
    pub id: i64,
    pub book_id: i64,
    pub ord: i64,
    pub path: String,
    pub fingerprint: String,
}

pub(super) async fn read(db: &mut SqliteConnection) -> sqlx::Result<Vec<Stored>> {
    let books = sqlx::query_as::<_, (i64, String, bool, String, String, i64)>(
        "SELECT id, folder_path, missing_since IS NULL, coalesce(json_extract(file_values, '$.title'), title),
         coalesce(json_extract(file_values, '$.authors'), authors), duration_ms FROM audiobooks
         ORDER BY id",
    )
    .fetch_all(&mut *db)
    .await?;
    let mut files_by_book = HashMap::<_, Vec<_>>::new();
    for file in sqlx::query_as::<_, StoredFile>(
        "SELECT id, book_id, ord, path, fingerprint FROM audiobook_files ORDER BY book_id, ord",
    )
    .fetch_all(db)
    .await?
    {
        files_by_book.entry(file.book_id).or_default().push(file);
    }
    Ok(books
        .into_iter()
        .map(
            |(id, folder, present, title, authors, duration_ms)| Stored {
                id,
                folder,
                present,
                title,
                authors,
                duration_ms,
                files: files_by_book.remove(&id).unwrap_or_default(),
            },
        )
        .collect())
}

pub(super) async fn mark_missing(db: &mut SqliteConnection, id: i64) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE audiobooks SET missing_since = unixepoch() WHERE id = ? AND missing_since IS NULL",
    )
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

pub(super) async fn save(
    db: &mut SqliteConnection,
    matched: identity::Match<'_>,
    book: &Book,
    visible: &serde_json::Value,
) -> sqlx::Result<i64> {
    let first = &book.files[0];
    let kind = if book.files.len() == 1 && matches!(first.container.as_str(), "M4A" | "M4B") {
        "m4b"
    } else {
        "files"
    };
    let duration: i64 = book.files.iter().map(|file| file.duration_ms).sum();
    let format = first.format();
    let meta = &book.meta;
    let previous = matched.previous.map(|book| book.id);
    let authors = serde_json::json!(&meta.authors).to_string();
    let id = sqlx::query_scalar::<_, i64>(
        "INSERT INTO audiobooks (id, folder_path, title, authors, narrators, series, series_index,
          year, genre, description, cover_source, cover_ref, cover_hash, dominant_color,
          duration_ms, format_summary, kind, file_values)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                 json_object('authors',json(?),'year',?,'description',?,'title',?))
         ON CONFLICT(id) DO UPDATE SET folder_path=excluded.folder_path, title=excluded.title,
          file_values=excluded.file_values,
          authors=excluded.authors,
          narrators=excluded.narrators, series=excluded.series,
          series_index=excluded.series_index, year=excluded.year, genre=excluded.genre,
          description=excluded.description,
          cover_source=excluded.cover_source, cover_ref=excluded.cover_ref,
          cover_hash=excluded.cover_hash, dominant_color=excluded.dominant_color, duration_ms=excluded.duration_ms,
          format_summary=excluded.format_summary, kind=excluded.kind, missing_since=NULL
         WHERE (folder_path,title,file_values,authors,narrators,series,series_index,year,genre,
                description,cover_source,cover_ref,cover_hash,dominant_color,duration_ms,
                format_summary,kind,missing_since)
         IS NOT (excluded.folder_path,excluded.title,excluded.file_values,
                 excluded.authors,
                 excluded.narrators,excluded.series,excluded.series_index,
                 excluded.year,excluded.genre,
                 excluded.description,
                 excluded.cover_source,excluded.cover_ref,excluded.cover_hash,excluded.dominant_color,
                 excluded.duration_ms,excluded.format_summary,excluded.kind,NULL)
         RETURNING id",
    )
    .bind(previous)
    .bind(&book.folder)
    .bind(visible["title"]["value"].as_str().unwrap_or(&meta.title))
    .bind(visible["authors"]["value"].as_array().map_or_else(||"[]".into(),|v| serde_json::json!(v).to_string()))
    .bind(visible["narrators"]["value"].as_array().map_or_else(||"[]".into(),|v| serde_json::json!(v).to_string()))
    .bind(visible["series"]["value"].as_str())
    .bind(visible["seriesIndex"]["value"].as_f64())
    .bind(visible["year"]["value"].as_i64())
    .bind(visible["genres"]["value"][0].as_str())
    .bind(visible["description"]["value"].as_str())
    .bind(book.cover.source)
    .bind(&book.cover.reference)
    .bind(&book.cover.hash)
    .bind(&book.cover.color)
    .bind(duration)
    .bind(if book.files.iter().all(|file| file.container == first.container) {
        Some(format)
    } else {
        None
    })
    .bind(kind)
    .bind(&authors)
    .bind(meta.year)
    .bind(&meta.description)
    .bind(&meta.title)
    .fetch_optional(&mut *db)
    .await?
    .or(previous)
    .ok_or(sqlx::Error::RowNotFound)?;
    files::save(db, id, book, matched).await?;
    Ok(id)
}

use std::collections::{BTreeMap, HashMap, HashSet};

use sqlx::SqliteConnection;

use super::{Book, chapters};
use crate::{Scope, credits::norm};

pub(super) struct Stored {
    pub id: i64,
    pub folder: String,
    pub present: bool,
    title: String,
    authors: String,
    duration_ms: i64,
    pub files: Vec<StoredFile>,
}

#[derive(sqlx::FromRow)]
pub(super) struct StoredFile {
    id: i64,
    book_id: i64,
    path: String,
    fingerprint: String,
}

impl Stored {
    fn signature(&self) -> Vec<&str> {
        let mut keys: Vec<_> = self
            .files
            .iter()
            .map(|file| file.fingerprint.as_str())
            .collect();
        keys.sort_unstable();
        keys
    }

    fn matches_retagged_file(&self, book: &Book) -> bool {
        let ([old], [file]) = (self.files.as_slice(), book.files.as_slice()) else {
            return false;
        };
        if old.path != file.path
            || self.duration_ms.abs_diff(file.read.audio.duration_ms) > 50
            || norm(&self.title) != norm(&book.meta.title)
            || book.meta.authors.is_empty()
        {
            return false;
        }
        let authors = serde_json::from_str::<Vec<String>>(&self.authors).unwrap_or_default();
        authors.iter().map(|author| norm(author)).eq(book
            .meta
            .authors
            .iter()
            .map(|author| norm(author)))
    }
}

pub(super) async fn read(db: &mut SqliteConnection) -> sqlx::Result<Vec<Stored>> {
    let books = sqlx::query_as::<_, (i64, String, bool, String, String, i64)>(
        "SELECT id, folder_path, missing_since IS NULL, title,
         coalesce(json_extract(file_values, '$.authors'), authors), duration_ms FROM audiobooks",
    )
    .fetch_all(&mut *db)
    .await?;
    let mut files_by_book = HashMap::<_, Vec<_>>::new();
    for file in sqlx::query_as::<_, StoredFile>(
        "SELECT id, book_id, path, fingerprint FROM audiobook_files",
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

/// Keep unchanged copies separate. A unique content match wins over a different book now at
/// the old path. Same-path edits can match by shared content or unchanged single-file metadata.
pub(super) fn plan(
    old: &[Stored],
    books: &[Book],
    protected: &HashSet<String>,
    scope: &Scope,
) -> Vec<Option<i64>> {
    let paths: HashMap<_, _> = old
        .iter()
        .filter(|book| book.present)
        .map(|book| (book.folder.as_str(), book))
        .collect();
    let mut ids: Vec<_> = books
        .iter()
        .map(|book| {
            paths
                .get(book.folder.as_str())
                .filter(|prior| prior.signature() == book.signature())
                .map(|prior| prior.id)
        })
        .collect();
    let mut used: HashSet<_> = ids.iter().flatten().copied().collect();
    let mut candidates = BTreeMap::<_, Vec<_>>::new();
    let mut destinations = BTreeMap::<_, Vec<_>>::new();
    for book in old.iter().filter(|b| {
        !used.contains(&b.id)
            && !protected.contains(&b.folder)
            && (!b.present || scope.contains(&b.folder))
    }) {
        candidates
            .entry(book.signature())
            .or_default()
            .push(book.id);
    }
    for (index, book) in books
        .iter()
        .enumerate()
        .filter(|(index, _)| ids[*index].is_none())
    {
        destinations
            .entry(book.signature())
            .or_default()
            .push(index);
    }
    for (signature, to) in destinations {
        if let [index] = to.as_slice()
            && let Some([id]) = candidates.get(&signature).map(Vec::as_slice)
        {
            ids[*index] = Some(*id);
            used.insert(*id);
        }
    }
    for (id, book) in ids.iter_mut().zip(books).filter(|(id, _)| id.is_none()) {
        if let Some(prior) = paths.get(book.folder.as_str())
            && (prior.files.iter().any(|old| {
                book.files
                    .iter()
                    .any(|file| file.fingerprint == old.fingerprint)
            }) || prior.matches_retagged_file(book))
            && used.insert(prior.id)
        {
            *id = Some(prior.id);
        }
    }
    ids
}

pub(super) fn missing(old: &Stored, replacement: &Book) -> usize {
    let retained = file_ids(&old.files, replacement)
        .into_iter()
        .flatten()
        .count();
    old.files.len() - retained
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
    id: Option<i64>,
    book: &Book,
) -> sqlx::Result<()> {
    let first = &book.files[0];
    let kind = if book.files.len() == 1 && matches!(first.container(), "M4A" | "M4B") {
        "m4b"
    } else {
        "files"
    };
    let duration: i64 = book
        .files
        .iter()
        .map(|file| file.read.audio.duration_ms)
        .sum();
    let format = first.format();
    let meta = &book.meta;
    let id = sqlx::query_scalar::<_, i64>(
        "INSERT INTO audiobooks (id, folder_path, title, authors, narrators, series, series_index,
          year, genre, description, cover_source, cover_ref, cover_hash, dominant_color,
          duration_ms, format_summary, kind, file_values)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                 json_object('authors',json(?),'year',?,'description',?))
         ON CONFLICT(id) DO UPDATE SET folder_path=excluded.folder_path, title=excluded.title,
          file_values=excluded.file_values,
          authors=coalesce(json_extract(audiobooks.override_values,'$.authors'),excluded.authors),
          narrators=excluded.narrators, series=excluded.series,
          series_index=excluded.series_index, year=coalesce(json_extract(audiobooks.override_values,'$.year'),excluded.year), genre=excluded.genre,
          description=coalesce(json_extract(audiobooks.override_values,'$.description'),excluded.description),
          cover_source=excluded.cover_source, cover_ref=excluded.cover_ref,
          cover_hash=excluded.cover_hash, dominant_color=excluded.dominant_color, duration_ms=excluded.duration_ms,
          format_summary=excluded.format_summary, kind=excluded.kind, missing_since=NULL
         RETURNING id",
    )
    .bind(id)
    .bind(&book.folder)
    .bind(&meta.title)
    .bind(serde_json::json!(&meta.authors).to_string())
    .bind(serde_json::json!(&meta.narrators).to_string())
    .bind(&meta.series)
    .bind(meta.series_index)
    .bind(meta.year)
    .bind(&meta.genre)
    .bind(&meta.description)
    .bind(book.cover.source)
    .bind(&book.cover.reference)
    .bind(&book.cover.hash)
    .bind(&book.cover.color)
    .bind(duration)
    .bind(if book.files.iter().all(|file| file.container() == first.container()) {
        Some(format)
    } else {
        None
    })
    .bind(kind)
    .bind(serde_json::json!(&meta.authors).to_string())
    .bind(meta.year)
    .bind(&meta.description)
    .fetch_one(&mut *db)
    .await?;
    save_files(db, id, book).await
}

async fn save_files(db: &mut SqliteConnection, id: i64, book: &Book) -> sqlx::Result<()> {
    let old = sqlx::query_as::<_, StoredFile>(
        "SELECT id, book_id, path, fingerprint FROM audiobook_files WHERE book_id = ? ORDER BY ord",
    )
    .bind(id)
    .fetch_all(&mut *db)
    .await?;
    let file_ids = file_ids(&old, book);
    sqlx::query("DELETE FROM audiobook_files WHERE book_id = ?")
        .bind(id)
        .execute(&mut *db)
        .await?;
    let mut position = 0_i64;
    let mut index = 0_i64;
    for (ord, (file_id, file)) in (0_i64..).zip(file_ids.into_iter().zip(&book.files)) {
        let duration = file.read.audio.duration_ms;
        let file_id = sqlx::query_scalar::<_, i64>(
            "INSERT INTO audiobook_files (id, book_id, path, fingerprint, duration_ms, ord, codec)
             VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(file_id)
        .bind(id)
        .bind(&file.path)
        .bind(&file.fingerprint)
        .bind(duration)
        .bind(ord)
        .bind(file.codec())
        .fetch_one(&mut *db)
        .await?;
        for chapter in chapters::read(file, index) {
            sqlx::query(
                "INSERT INTO audiobook_chapters (book_id, idx, title, start_ms, end_ms, file_id, file_offset_ms)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(id)
            .bind(index)
            .bind(chapter.title)
            .bind(position.saturating_add(chapter.start))
            .bind(position.saturating_add(chapter.end))
            .bind(file_id)
            .bind(chapter.start)
            .execute(&mut *db)
            .await?;
            index += 1;
        }
        position = position.saturating_add(duration);
    }
    if !old.is_empty() {
        reconcile_positions(db, id, position).await?;
    }
    Ok(())
}

/// Positions are absolute within the book. Rebuild their chapter references in the scan
/// transaction without turning a rescan into listening activity.
async fn reconcile_positions(
    db: &mut SqliteConnection,
    id: i64,
    duration: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE audiobook_progress AS p SET
            position_ms = min(p.position_ms, ?2),
            finished = (p.position_ms >= ?2),
            chapter_idx = (SELECT idx FROM audiobook_chapters
                           WHERE book_id = ?1 AND start_ms <= min(p.position_ms, ?2)
                           ORDER BY idx DESC LIMIT 1)
         WHERE p.book_id = ?1",
    )
    .bind(id)
    .bind(duration)
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "UPDATE audiobook_bookmarks AS m SET
            position_ms = min(m.position_ms, ?2),
            chapter_idx = (SELECT idx FROM audiobook_chapters
                           WHERE book_id = ?1 AND start_ms <= min(m.position_ms, ?2)
                           ORDER BY idx DESC LIMIT 1)
         WHERE m.book_id = ?1",
    )
    .bind(id)
    .bind(duration)
    .execute(db)
    .await?;
    Ok(())
}

fn file_ids(old: &[StoredFile], book: &Book) -> Vec<Option<i64>> {
    let paths: HashMap<_, _> = old
        .iter()
        .map(|file| (file.path.as_str(), file.id))
        .collect();
    let mut ids: Vec<_> = book
        .files
        .iter()
        .map(|file| paths.get(file.path.as_str()).copied())
        .collect();
    let mut used: HashSet<_> = ids.iter().flatten().copied().collect();
    for same_name in [true, false] {
        for (index, file) in book.files.iter().enumerate() {
            if ids[index].is_some() {
                continue;
            }
            if let Some(prior) = old.iter().find(|prior| {
                prior.fingerprint == file.fingerprint
                    && !used.contains(&prior.id)
                    && (!same_name || name(&prior.path) == name(&file.path))
            }) {
                ids[index] = Some(prior.id);
                used.insert(prior.id);
            }
        }
    }
    ids
}

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

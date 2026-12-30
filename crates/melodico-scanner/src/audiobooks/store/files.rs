use super::{Book, identity};
use crate::audiobooks::metadata::File;
use melodico_core::audiobooks::FINISH_WINDOW_MS;
use sqlx::SqliteConnection;

#[derive(sqlx::FromRow)]
struct Chapter {
    idx: i64,
    title: String,
    start_ms: i64,
    end_ms: i64,
    file_id: i64,
    file_offset_ms: i64,
}

pub(super) async fn save(
    db: &mut SqliteConnection,
    id: i64,
    book: &Book,
    matched: identity::Match<'_>,
) -> sqlx::Result<()> {
    // When the ID sequence changes, release unique (book, ord) and (book, path)
    // pairs before reinserting the matched files. Otherwise update in place.
    let same_order = matched.previous.is_some_and(|prior| {
        prior
            .files
            .iter()
            .map(|file| (file.ord, Some(file.id)))
            .eq((0_i64..).zip(matched.file_ids.iter().copied()))
    });
    if !same_order && matched.previous.is_some() {
        sqlx::query("DELETE FROM audiobook_files WHERE book_id = ?")
            .bind(id)
            .execute(&mut *db)
            .await?;
    }
    let mut ids = Vec::with_capacity(book.files.len());
    let mut changed = false;
    for (ord, (file_id, file)) in (0_i64..).zip(matched.file_ids.into_iter().zip(&book.files)) {
        if same_order && let Some(file_id) = file_id {
            changed |= update(db, file_id, file).await? || file.analysis.is_none();
            ids.push(file_id);
        } else {
            let file_id = sqlx::query_scalar::<_, i64>(
                "INSERT INTO audiobook_files (id, book_id, path, fingerprint, duration_ms, ord, codec, analysis)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
            )
            .bind(file_id).bind(id).bind(&file.path).bind(&file.fingerprint)
            .bind(file.duration_ms).bind(ord).bind(&file.codec).bind(&file.analysis)
            .fetch_one(&mut *db).await?;
            ids.push(file_id);
            changed = true;
        }
    }
    if !changed && !book.portable_chapters {
        return Ok(());
    }

    let (duration, timeline_changed) = save_chapters(db, id, book, ids, same_order).await?;
    if let Some(previous) = matched.previous
        && !previous.files.is_empty()
        && (timeline_changed || previous.duration_ms != duration)
    {
        reconcile_positions(
            db,
            id,
            (previous.duration_ms != duration).then_some(duration),
        )
        .await?;
    }
    Ok(())
}

async fn save_chapters(
    db: &mut SqliteConnection,
    id: i64,
    book: &Book,
    ids: Vec<i64>,
    same_order: bool,
) -> sqlx::Result<(i64, bool)> {
    let prior = if same_order {
        sqlx::query_as::<_, Chapter>(
            "SELECT idx,title,start_ms,end_ms,file_id,file_offset_ms
            FROM audiobook_chapters WHERE book_id=? ORDER BY idx",
        )
        .bind(id)
        .fetch_all(&mut *db)
        .await?
    } else {
        Vec::new()
    };
    let mut prior = prior.into_iter();
    let mut position = 0_i64;
    let mut index = 0_i64;
    let mut timeline_changed = false;
    for (file_id, file) in ids.into_iter().zip(&book.files) {
        for chapter in &file.chapters {
            let fallback;
            let title = if let Some(title) = &chapter.title {
                title
            } else {
                fallback = format!("Capitolo {}", index + 1);
                &fallback
            };
            let start = position.saturating_add(chapter.start);
            let end = position.saturating_add(chapter.end);
            let old = prior.next();
            let stable = old.as_ref().is_some_and(|row| {
                row.idx == index
                    && row.start_ms == start
                    && row.end_ms == end
                    && row.file_id == file_id
                    && row.file_offset_ms == chapter.start
            });
            timeline_changed |= !stable;
            if !stable || old.is_none_or(|row| row.title != *title) {
                sqlx::query(
                    "INSERT INTO audiobook_chapters (book_id, idx, title, start_ms, end_ms, file_id, file_offset_ms)
                     VALUES (?, ?, ?, ?, ?, ?, ?)
                     ON CONFLICT(book_id,idx) DO UPDATE SET title=excluded.title,
                     start_ms=excluded.start_ms,end_ms=excluded.end_ms,file_id=excluded.file_id,
                     file_offset_ms=excluded.file_offset_ms",
                )
                .bind(id).bind(index).bind(title).bind(start).bind(end).bind(file_id).bind(chapter.start)
                .execute(&mut *db).await?;
            }
            index += 1;
        }
        position = position.saturating_add(file.duration_ms);
    }
    if same_order && (timeline_changed || prior.next().is_some()) {
        timeline_changed = true;
        sqlx::query("DELETE FROM audiobook_chapters WHERE book_id=? AND idx>=?")
            .bind(id)
            .bind(index)
            .execute(&mut *db)
            .await?;
    }
    Ok((position, timeline_changed))
}

async fn update(db: &mut SqliteConnection, id: i64, file: &File) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE audiobook_files SET path=?2,fingerprint=?3,duration_ms=?4,codec=?5,analysis=?6
            WHERE id=?1 AND (path,fingerprint,duration_ms,codec,analysis) IS NOT (?2,?3,?4,?5,?6)",
    )
    .bind(id)
    .bind(&file.path)
    .bind(&file.fingerprint)
    .bind(file.duration_ms)
    .bind(&file.codec)
    .bind(&file.analysis)
    .execute(db)
    .await?;
    Ok(result.rows_affected() != 0)
}

/// Positions are absolute within the book. Rebuild their chapter references in the scan
/// transaction without turning a rescan into listening activity. A marker edit alone
/// must preserve completion, which can reflect the listener's auto-finish setting.
///
/// Files that went missing can come back. A position past the new end stays as saved, for the
/// readers to limit, and a shorter book is never marked finished. Only a book that grew past
/// the place where its listener finished it is in progress again.
async fn reconcile_positions(
    db: &mut SqliteConnection,
    id: i64,
    duration: Option<i64>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE audiobook_progress AS p SET
            finished = p.finished AND
                (?2 IS NULL OR p.position_ms >= ?2 OR (?2 > ?3 AND ?2 - p.position_ms < ?3)),
            chapter_idx = (SELECT idx FROM audiobook_chapters
                           WHERE book_id = ?1 AND start_ms <= p.position_ms
                           ORDER BY idx DESC LIMIT 1)
         WHERE p.book_id = ?1",
    )
    .bind(id)
    .bind(duration)
    .bind(FINISH_WINDOW_MS)
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "UPDATE audiobook_bookmarks AS m SET
            chapter_idx = (SELECT idx FROM audiobook_chapters
                           WHERE book_id = ?1 AND start_ms <= m.position_ms
                           ORDER BY idx DESC LIMIT 1)
         WHERE m.book_id = ?1",
    )
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Reproject a validated timeline in the same transaction as the decision.
/// These are existing recordings. Keep their IDs, analysis, positions and completion.
pub(crate) async fn project_timeline(
    db: &mut SqliteConnection,
    id: i64,
    files: &serde_json::Value,
) -> sqlx::Result<()> {
    let list = files
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or(sqlx::Error::RowNotFound)?;
    let rows=sqlx::query_as::<_,(i64,String,String,i64,i64)>(
        "SELECT id,path,fingerprint,duration_ms,ord FROM audiobook_files WHERE book_id=? ORDER BY ord")
        .bind(id).fetch_all(&mut *db).await?;
    if rows.len() != list.len() {
        return Err(sqlx::Error::RowNotFound);
    }
    let shift = rows.last().ok_or(sqlx::Error::RowNotFound)?.4 + 1;
    let mut existing = std::collections::HashMap::new();
    for (file_id, path, hash, duration, _) in &rows {
        existing.insert(
            path.rsplit('/').next().unwrap_or_default(),
            (*file_id, hash, *duration),
        );
    }
    let mut order = Vec::with_capacity(rows.len());
    for file in list {
        let name = file["path"].as_str().ok_or(sqlx::Error::RowNotFound)?;
        let (file_id, hash, duration) = existing.remove(name).ok_or(sqlx::Error::RowNotFound)?;
        if file["fingerprint"] != *hash
            || file["durationMs"] != duration
            || file["chapters"].as_array().is_none_or(Vec::is_empty)
        {
            return Err(sqlx::Error::RowNotFound);
        }
        order.push(file_id);
    }
    if !rows.iter().map(|r| r.0).eq(order.iter().copied()) {
        sqlx::query("UPDATE audiobook_files SET ord=ord+? WHERE book_id=?")
            .bind(shift)
            .bind(id)
            .execute(&mut *db)
            .await?;
        for (ord, file_id) in (0_i64..).zip(order) {
            sqlx::query("UPDATE audiobook_files SET ord=? WHERE id=? AND book_id=?")
                .bind(ord)
                .bind(file_id)
                .bind(id)
                .execute(&mut *db)
                .await?;
        }
    }
    sqlx::query("DELETE FROM audiobook_chapters WHERE book_id=?")
        .bind(id)
        .execute(&mut *db)
        .await?;
    sqlx::query("INSERT INTO audiobook_chapters(book_id,idx,title,start_ms,end_ms,file_id,file_offset_ms)
        SELECT ?1,n-1,coalesce(json_extract(chapter,'$.title.value'),'Capitolo '||n),
            json_extract(chapter,'$.startMs'),json_extract(chapter,'$.endMs'),file_id,json_extract(chapter,'$.fileOffsetMs')
        FROM (SELECT row_number() OVER (ORDER BY f.ord,c.key) AS n,f.id AS file_id,c.value AS chapter
            FROM json_each(?2) j JOIN audiobook_files f ON f.book_id=?1 AND f.ord=j.key
            JOIN json_each(j.value,'$.chapters') c)")
        .bind(id).bind(sqlx::types::Json(files)).execute(&mut *db).await?;
    reconcile_positions(db, id, None).await
}

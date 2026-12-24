use std::path::{Component, Path};

use super::{AudiobookChapter, AudiobookDetail, AudiobookFile, catalogue};
use crate::{db::Db, library::Error};

pub async fn detail(db: &Db, user: i64, id: i64) -> Result<AudiobookDetail, Error> {
    let mut tx = db.read().begin().await?;
    let book = catalogue::card(&mut tx, user, id).await?;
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

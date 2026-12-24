use crate::{db::Db, library::Error};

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

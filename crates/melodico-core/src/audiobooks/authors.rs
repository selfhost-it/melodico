//! Stable identities for the names in audiobook tags.

mod similar;
pub use similar::{AudiobookSimilarAuthor, similar};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{db::Db, library::Error, playlists::CoverFile};

#[derive(Serialize, ToSchema)]
pub struct AudiobookAuthor {
    pub id: i64,
    pub name: String,
    pub tag_name: String,
    pub sort_name: Option<String>,
    /// SHA-256 of the portrait, null when the author has no photo.
    pub image: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct AudiobookAuthors {
    pub items: Vec<AudiobookAuthor>,
}

/// Only authors credited on a book still in the library.
pub async fn list(db: &Db) -> Result<AudiobookAuthors, Error> {
    let items = sqlx::query_as!(
        AudiobookAuthor,
        r#"SELECT DISTINCT a.id AS "id!", coalesce(a.display_name, a.name) AS "name!: String",
                a.name AS "tag_name!", a.sort_name, a.image_hash AS image
         FROM audiobooks AS b
         JOIN json_each(b.authors) AS j
         JOIN audiobook_authors AS a ON a.name = j.value
         WHERE b.missing_since IS NULL
         ORDER BY a.id"#
    )
    .fetch_all(db.read())
    .await?;
    Ok(AudiobookAuthors { items })
}

#[derive(Serialize, ToSchema)]
pub struct AudiobookAuthorDetail {
    pub id: i64,
    pub name: String,
    pub tag_name: String,
    pub sort_name: Option<String>,
    pub image: Option<String>,
    pub bio: Option<String>,
    pub linked: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AudiobookAuthorEdit {
    /// Omit to keep the current value or send an empty string to use the tag.
    pub name: Option<String>,
    /// An empty string restores automatic sorting.
    pub sort_name: Option<String>,
}

pub async fn detail(db: &Db, id: i64) -> Result<AudiobookAuthorDetail, Error> {
    sqlx::query_as!(
        AudiobookAuthorDetail,
        r#"SELECT id, coalesce(display_name, name) AS "name!: String", name AS tag_name,
                  sort_name, image_hash AS image, bio, book_author_id IS NOT NULL AS "linked!: bool"
           FROM audiobook_authors WHERE id = ? AND EXISTS (
               SELECT 1 FROM audiobooks AS b JOIN json_each(b.authors) AS j
               WHERE b.missing_since IS NULL AND audiobook_authors.name = j.value)"#,
        id
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)
}

fn trimmed(value: Option<&str>) -> Result<Option<&str>, Error> {
    let name = value.map(str::trim);
    if name.is_some_and(|s| s.chars().count() > 200) {
        return Err(Error::Invalid("a name has at most 200 characters"));
    }
    Ok(name)
}

pub async fn edit(
    db: &Db,
    id: i64,
    changes: &AudiobookAuthorEdit,
) -> Result<AudiobookAuthorDetail, Error> {
    let name = trimmed(changes.name.as_deref())?;
    let sort = trimmed(changes.sort_name.as_deref())?;
    sqlx::query_as!(
        AudiobookAuthorDetail,
        r#"UPDATE audiobook_authors SET
           display_name = CASE WHEN ? IS NULL THEN display_name ELSE nullif(?, '') END,
           sort_name = CASE WHEN ? IS NULL THEN sort_name ELSE nullif(?, '') END
           WHERE id = ? AND EXISTS (
               SELECT 1 FROM audiobooks AS b JOIN json_each(b.authors) AS j
               WHERE b.missing_since IS NULL AND audiobook_authors.name = j.value)
           RETURNING id AS "id!", coalesce(display_name, name) AS "name!: String", name AS "tag_name!",
                     sort_name, image_hash AS image, bio, book_author_id IS NOT NULL AS "linked!: bool""#,
        name,
        name,
        sort,
        sort,
        id
    )
    .fetch_optional(db.write())
    .await?
    .ok_or(Error::NotFound)
}

pub async fn image(db: &Db, id: i64) -> Result<Option<CoverFile>, Error> {
    let row = sqlx::query!(
        "SELECT image_ref, image_hash FROM audiobook_authors WHERE id = ? AND EXISTS (
             SELECT 1 FROM audiobooks AS b JOIN json_each(b.authors) AS j
             WHERE b.missing_since IS NULL AND audiobook_authors.name = j.value)",
        id
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)?;
    Ok(row
        .image_ref
        .zip(row.image_hash)
        .map(|(reference, hash)| CoverFile { reference, hash }))
}

/// Return the previous reference so the caller can remove an unused upload.
pub async fn set_image(
    db: &Db,
    id: i64,
    file: Option<&CoverFile>,
) -> Result<Option<String>, Error> {
    let mut tx = db.write().begin().await?;
    let previous = sqlx::query_scalar!(
        "SELECT image_ref FROM audiobook_authors WHERE id = ? AND EXISTS (
             SELECT 1 FROM audiobooks AS b JOIN json_each(b.authors) AS j
             WHERE b.missing_since IS NULL AND audiobook_authors.name = j.value)",
        id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    let reference = file.map(|f| f.reference.as_str());
    let hash = file.map(|f| f.hash.as_str());
    sqlx::query!(
        "UPDATE audiobook_authors SET image_ref = ?, image_hash = ? WHERE id = ?",
        reference,
        hash,
        id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(previous)
}

pub async fn image_in_use(db: &Db, reference: &str) -> Result<bool, Error> {
    Ok(sqlx::query_scalar!(
        "SELECT id FROM audiobook_authors WHERE image_ref = ? LIMIT 1",
        reference
    )
    .fetch_optional(db.read())
    .await?
    .is_some())
}

#[cfg(test)]
mod tests;

//! Connect local credits to catalog authors without changing their names or manual portraits.
use super::{
    OPEN_LIBRARY,
    import::Plan,
    model::{Author, Page, WorkRef},
    store::{self, AuthorMetadata, Image},
};
use crate::{db::Db, library::Error};
use sqlx::SqliteConnection;

fn matches(name: &str, author: &Author, norm: fn(&str) -> String) -> bool {
    let name = norm(name);
    !name.is_empty()
        && (name == norm(&author.name)
            || author.alternate_names.iter().any(|alt| name == norm(alt)))
}

fn portrait(current: Option<&str>, photo: Option<&Image>) -> Option<Image> {
    if current.is_some_and(|path| !path.starts_with("openlibrary/")) {
        return None;
    }
    photo.map(|image| Image {
        reference: format!("openlibrary/photos/{}.jpg", image.reference),
        hash: image.hash.clone(),
    })
}

/// Missing is a confirmed absence. An interrupted or invalid download leaves the portrait alone.
#[derive(Clone, Copy)]
pub enum Photo<'a> {
    Available(&'a Image),
    Missing,
    Failed,
}

impl<'a> Photo<'a> {
    fn image(self) -> Option<&'a Image> {
        match self {
            Self::Available(image) => Some(image),
            Self::Missing | Self::Failed => None,
        }
    }
}

async fn connect(
    tx: &mut SqliteConnection,
    id: i64,
    catalog: i64,
    current: Option<&str>,
    photo: Photo<'_>,
) -> Result<(), Error> {
    let image = portrait(current, photo.image());
    // A replacement without a portrait must not show the previous catalog author's face.
    let replace = image.is_some()
        || matches!(photo, Photo::Missing)
            && current.is_some_and(|path| path.starts_with("openlibrary/"));
    sqlx::query(
        "UPDATE audiobook_authors SET book_author_id=?1, linked_at=unixepoch(),
        image_ref=CASE WHEN ?2 THEN ?3 ELSE image_ref END,
        image_hash=CASE WHEN ?2 THEN ?4 ELSE image_hash END
        WHERE id=?5",
    )
    .bind(catalog)
    .bind(replace)
    .bind(image.as_ref().map(|p| &p.reference))
    .bind(image.as_ref().map(|p| &p.hash))
    .bind(id)
    .execute(tx)
    .await?;
    Ok(())
}

/// The UPDATE of the book has registered new credits. Match only the final names on this book.
pub(super) async fn imported(
    tx: &mut SqliteConnection,
    plan: &Plan<'_>,
    ids: &[i64],
) -> Result<usize, Error> {
    if plan.provider != OPEN_LIBRARY || ids.is_empty() {
        return Ok(0);
    }
    let credits: Vec<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT DISTINCT a.id, a.name, a.image_ref FROM audiobooks b
         JOIN json_each(b.authors) j JOIN audiobook_authors a ON a.name=j.value
         WHERE b.id=? AND a.book_author_id IS NULL",
    )
    .bind(plan.book_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut linked = 0;
    for (id, name, current) in credits {
        if let Some((catalog, (_, photo))) = ids
            .iter()
            .zip(plan.authors)
            .find(|(_, (author, _))| matches(&name, author, plan.norm))
        {
            connect(
                tx,
                id,
                *catalog,
                current.as_deref(),
                photo.as_ref().map_or(Photo::Missing, Photo::Available),
            )
            .await?;
            linked += 1;
        }
    }
    Ok(linked)
}

pub async fn link(
    db: &Db,
    id: i64,
    author: &Author,
    photo: Photo<'_>,
    works: &Page<WorkRef>,
) -> Result<AuthorMetadata, Error> {
    let mut tx = db.begin_write().await?;
    let current: Option<String> = sqlx::query_scalar(
        "SELECT image_ref FROM audiobook_authors a WHERE a.id=? AND EXISTS (
         SELECT 1 FROM audiobooks b JOIN json_each(b.authors) j
         WHERE b.missing_since IS NULL AND a.name=j.value)",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    let catalog = store::upsert_author(
        &mut tx,
        OPEN_LIBRARY,
        author,
        photo.image(),
        Some((&works.items, works.total)),
    )
    .await?;
    if matches!(photo, Photo::Missing) {
        sqlx::query("UPDATE book_authors SET photo_ref=NULL,photo_hash=NULL WHERE id=?")
            .bind(catalog)
            .execute(&mut *tx)
            .await?;
    }
    connect(&mut tx, id, catalog, current.as_deref(), photo).await?;
    let saved = read(&mut tx, id).await?;
    tx.commit().await?;
    Ok(saved)
}

async fn read(conn: &mut SqliteConnection, id: i64) -> Result<AuthorMetadata, Error> {
    let row = sqlx::query(
        "SELECT c.* FROM audiobook_authors a JOIN book_authors c ON c.id=a.book_author_id
        WHERE a.id=? AND EXISTS (SELECT 1 FROM audiobooks b JOIN json_each(b.authors) j
        WHERE b.missing_since IS NULL AND a.name=j.value)",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(Error::NotFound)?;
    store::decode_author(&row)
}

pub async fn metadata(db: &Db, id: i64) -> Result<AuthorMetadata, Error> {
    read(&mut *db.read().acquire().await?, id).await
}

#[cfg(test)]
mod tests;

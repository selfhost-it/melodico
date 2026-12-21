//! One row per provider id. Callers hold the writer transaction through the whole import.
mod merge;

use serde::Serialize;
use serde_json::json;
use sqlx::{Row, SqliteConnection};
use std::collections::BTreeMap;

use super::model::{Author, Edition, Link, Rating, Work, WorkRef};
use crate::{db::Db, library::Error};

#[derive(Debug, Clone)]
pub struct Image {
    pub reference: String,
    pub hash: String,
}

pub async fn upsert_work(
    tx: &mut SqliteConnection,
    provider: &str,
    w: &Work,
    rating: Option<Rating>,
    edition_count: u64,
) -> Result<i64, Error> {
    merge::work(tx, provider, w).await?;
    Ok(sqlx::query_scalar(
        "INSERT INTO book_works(provider,provider_id,title,subtitle,description,first_publish_year,
            subjects,cover_ids,rating_average,rating_count,edition_count,links,fetched_at)
         VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT(provider,provider_id) DO UPDATE SET
            title=excluded.title,subtitle=excluded.subtitle,description=excluded.description,
            first_publish_year=excluded.first_publish_year,subjects=excluded.subjects,
            cover_ids=excluded.cover_ids,rating_average=excluded.rating_average,
            rating_count=excluded.rating_count,edition_count=excluded.edition_count,
            links=excluded.links,fetched_at=excluded.fetched_at RETURNING id",
    )
    .bind(provider)
    .bind(&w.id)
    .bind(&w.title)
    .bind(&w.subtitle)
    .bind(&w.description)
    .bind(w.first_publish_year)
    .bind(json!(w.subjects).to_string())
    .bind(json!(w.cover_ids).to_string())
    .bind(rating.map(|r| r.average))
    .bind(rating.map(|r| i64::from(r.count)))
    .bind(i64::try_from(edition_count).unwrap_or(i64::MAX))
    .bind(json!(w.links).to_string())
    .bind(w.fetched_at)
    .fetch_one(tx)
    .await?)
}

pub async fn upsert_edition(
    tx: &mut SqliteConnection,
    work: i64,
    provider: &str,
    e: &Edition,
) -> Result<i64, Error> {
    merge::edition(tx, provider, e).await?;
    Ok(sqlx::query_scalar(
        "INSERT INTO book_editions(work_id,provider,provider_id,title,subtitle,isbn_10,isbn_13,
            languages,publishers,publish_date,pages,physical_format,cover_ids,external_ids,fetched_at)
         VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT(provider,provider_id) DO UPDATE SET
            work_id=excluded.work_id,title=excluded.title,subtitle=excluded.subtitle,
            isbn_10=excluded.isbn_10,isbn_13=excluded.isbn_13,languages=excluded.languages,
            publishers=excluded.publishers,publish_date=excluded.publish_date,pages=excluded.pages,
            physical_format=excluded.physical_format,cover_ids=excluded.cover_ids,
            external_ids=excluded.external_ids,fetched_at=excluded.fetched_at RETURNING id")
        .bind(work).bind(provider).bind(&e.id).bind(&e.title).bind(&e.subtitle)
        .bind(json!(e.isbn_10).to_string()).bind(json!(e.isbn_13).to_string())
        .bind(json!(e.languages).to_string()).bind(json!(e.publishers).to_string())
        .bind(&e.publish_date).bind(e.pages.map(i64::from)).bind(&e.physical_format)
        .bind(json!(e.cover_ids).to_string()).bind(json!(e.external_ids).to_string()).bind(e.fetched_at)
        .fetch_one(tx).await?)
}

pub async fn upsert_author(
    tx: &mut SqliteConnection,
    provider: &str,
    a: &Author,
    photo: Option<&Image>,
    works: Option<(&[WorkRef], u64)>,
) -> Result<i64, Error> {
    merge::author(tx, provider, a).await?;
    Ok(sqlx::query_scalar(
        "INSERT INTO book_authors(provider,provider_id,name,alternate_names,bio,birth_date,
            death_date,photo_ref,photo_hash,links,external_ids,works,works_total,fetched_at)
         VALUES(?,?,?,?,?,?,?,?,?,?,?,coalesce(?,'[]'),?,?)
         ON CONFLICT(provider,provider_id) DO UPDATE SET
            name=excluded.name,alternate_names=excluded.alternate_names,bio=excluded.bio,
            birth_date=excluded.birth_date,death_date=excluded.death_date,
            photo_ref=coalesce(excluded.photo_ref,photo_ref),photo_hash=coalesce(excluded.photo_hash,photo_hash),
            links=excluded.links,external_ids=excluded.external_ids,
            works=CASE WHEN excluded.works_total IS NULL THEN works ELSE excluded.works END,
            works_total=coalesce(excluded.works_total,works_total),fetched_at=excluded.fetched_at RETURNING id")
        .bind(provider).bind(&a.id).bind(&a.name).bind(json!(a.alternate_names).to_string())
        .bind(&a.bio).bind(&a.birth_date).bind(&a.death_date)
        .bind(photo.map(|p|&p.reference)).bind(photo.map(|p|&p.hash))
        .bind(json!(a.links).to_string()).bind(json!(a.external_ids).to_string())
        .bind(works.map(|(items,_)|json!(items).to_string()))
        .bind(works.map(|(_,total)|i64::try_from(total).unwrap_or(i64::MAX)))
        .bind(a.fetched_at).fetch_one(tx).await?)
}

pub async fn set_work_authors(
    tx: &mut SqliteConnection,
    work: i64,
    authors: &[i64],
) -> Result<(), Error> {
    sqlx::query("DELETE FROM book_work_authors WHERE work_id=?")
        .bind(work)
        .execute(&mut *tx)
        .await?;
    for (position, author) in authors.iter().enumerate() {
        sqlx::query(
            "INSERT INTO book_work_authors(work_id,author_id,position) VALUES(?,?,?)
                     ON CONFLICT(work_id,author_id) DO NOTHING",
        )
        .bind(work)
        .bind(author)
        .bind(i64::try_from(position).unwrap())
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as=BookAuthorMetadata)]
pub struct AuthorMetadata {
    pub provider: String,
    pub provider_id: String,
    pub name: String,
    pub alternate_names: Vec<String>,
    pub bio: Option<String>,
    pub birth_date: Option<String>,
    pub death_date: Option<String>,
    pub photo: Option<String>,
    pub links: Vec<Link>,
    pub external_ids: BTreeMap<String, String>,
    pub works: Vec<WorkRef>,
    pub works_total: Option<i64>,
    pub fetched_at: i64,
}

pub async fn author_record(db: &Db, id: i64) -> Result<Option<AuthorMetadata>, Error> {
    let Some(row) = sqlx::query("SELECT * FROM book_authors WHERE id=?")
        .bind(id)
        .fetch_optional(db.read())
        .await?
    else {
        return Ok(None);
    };
    decode_author(&row).map(Some)
}

pub(super) fn decode_author(row: &sqlx::sqlite::SqliteRow) -> Result<AuthorMetadata, Error> {
    let invalid = |e: serde_json::Error| Error::Internal(e.to_string());
    Ok(AuthorMetadata {
        provider: row.try_get("provider")?,
        provider_id: row.try_get("provider_id")?,
        name: row.try_get("name")?,
        alternate_names: serde_json::from_str(row.try_get("alternate_names")?).map_err(invalid)?,
        bio: row.try_get("bio")?,
        birth_date: row.try_get("birth_date")?,
        death_date: row.try_get("death_date")?,
        photo: row.try_get("photo_hash")?,
        links: serde_json::from_str(row.try_get("links")?).map_err(invalid)?,
        external_ids: serde_json::from_str(row.try_get("external_ids")?).map_err(invalid)?,
        works: serde_json::from_str(row.try_get("works")?).map_err(invalid)?,
        works_total: row.try_get("works_total")?,
        fetched_at: row.try_get("fetched_at")?,
    })
}

#[cfg(test)]
mod tests;

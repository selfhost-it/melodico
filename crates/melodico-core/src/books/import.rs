//! Preview and apply use the same comparison against the latest file values.
pub use super::store::Image;
use super::{
    model::{Author, Edition, Rating, Work},
    store,
};
use crate::{db::Db, library::Error};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::SqliteConnection;
use utoipa::ToSchema;

pub const MAX_AUTHORS: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as=BookMode)]
pub enum Mode {
    #[default]
    Replace,
    Fill,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as=BookField)]
pub enum Field {
    Authors,
    Year,
    Description,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as=BookOutcome)]
pub enum Outcome {
    Same,
    Kept,
    Replaced,
    Added,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as=BookRow)]
pub struct Row {
    pub field: Field,
    pub file: Option<String>,
    pub provider: Option<String>,
    pub result: Option<String>,
    pub outcome: Outcome,
}

#[derive(Default, Debug, Deserialize)]
#[serde(default)]
pub struct FileValues {
    pub authors: Vec<String>,
    pub year: Option<i32>,
    pub description: Option<String>,
}
pub type Offered = FileValues;

pub async fn file_values(db: &Db, book: i64) -> Result<FileValues, Error> {
    read(&mut *db.read().acquire().await?, book).await
}

async fn read(tx: &mut SqliteConnection, book: i64) -> Result<FileValues, Error> {
    let file: String = sqlx::query_scalar(
        "SELECT file_values FROM audiobooks WHERE id=? AND missing_since IS NULL",
    )
    .bind(book)
    .fetch_optional(tx)
    .await?
    .ok_or(Error::NotFound)?;
    serde_json::from_str(&file).map_err(|e| Error::Internal(e.to_string()))
}

pub fn offered<'a>(work: &Work, authors: impl Iterator<Item = &'a Author>) -> Offered {
    Offered {
        authors: authors.take(MAX_AUTHORS).map(|a| a.name.clone()).collect(),
        year: work.first_publish_year,
        description: work.description.clone(),
    }
}

fn row(
    field: Field,
    file: Option<String>,
    provider: Option<String>,
    same: bool,
    mode: Mode,
) -> Row {
    let outcome = match (&file, &provider) {
        (None, None) => Outcome::Same,
        (None, Some(_)) => Outcome::Added,
        (Some(_), None) => Outcome::Kept,
        _ if same => Outcome::Same,
        _ if mode == Mode::Fill => Outcome::Kept,
        _ => Outcome::Replaced,
    };
    let result = if matches!(outcome, Outcome::Replaced | Outcome::Added) {
        provider.clone()
    } else {
        file.clone()
    };
    Row {
        field,
        file,
        provider,
        result,
        outcome,
    }
}

pub fn rows(file: &FileValues, offer: &Offered, mode: Mode, norm: fn(&str) -> String) -> Vec<Row> {
    let authors = |v: &FileValues| (!v.authors.is_empty()).then(|| v.authors.join(", "));
    let year = |v: &FileValues| v.year.map(|n| n.to_string());
    let plot = |v: &FileValues| {
        v.description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let same = file
        .authors
        .iter()
        .map(|s| norm(s))
        .eq(offer.authors.iter().map(|s| norm(s)));
    vec![
        row(Field::Authors, authors(file), authors(offer), same, mode),
        row(
            Field::Year,
            year(file),
            year(offer),
            file.year == offer.year,
            mode,
        ),
        row(
            Field::Description,
            plot(file),
            plot(offer),
            plot(file) == plot(offer),
            mode,
        ),
    ]
}

/// A decoded book cover. Author photographs only need an image reference and hash.
pub struct Cover {
    pub reference: String,
    pub hash: String,
    pub dominant_color: String,
}

/// Only an explicit opt-out can remove a previously imported cover.
pub enum CoverChoice {
    NoOffer,
    Files,
    Unavailable,
    Imported(Cover),
}

pub struct Plan<'a> {
    pub book_id: i64,
    pub user_id: i64,
    pub provider: &'a str,
    pub mode: Mode,
    pub work: &'a Work,
    pub rating: Option<Rating>,
    pub edition_count: u64,
    pub edition: Option<&'a Edition>,
    pub authors: &'a [(Author, Option<Image>)],
    pub cover: CoverChoice,
    pub norm: fn(&str) -> String,
}

pub struct Applied {
    pub linked: usize,
    pub cover: bool,
    pub authors: Vec<i64>,
}

async fn apply_cover(
    tx: &mut SqliteConnection,
    plan: &Plan<'_>,
    values: &mut serde_json::Value,
) -> Result<bool, Error> {
    match &plan.cover {
        CoverChoice::Files => Ok(false),
        CoverChoice::Imported(image) => {
            values["cover_ref"] = json!(image.reference);
            values["cover_hash"] = json!(image.hash);
            values["dominant_color"] = json!(image.dominant_color);
            Ok(true)
        }
        CoverChoice::NoOffer | CoverChoice::Unavailable => {
            // Read inside the write transaction so a concurrent import cannot undo a newer choice.
            let (previous, preference): (String, bool) = sqlx::query_as(
                "SELECT b.override_values, coalesce(i.use_cover, b.cover_hash IS NULL)
                 FROM audiobooks b LEFT JOIN audiobook_imports i ON i.book_id=b.id WHERE b.id=?",
            )
            .bind(plan.book_id)
            .fetch_one(tx)
            .await?;
            let previous: serde_json::Value =
                serde_json::from_str(&previous).map_err(|e| Error::Internal(e.to_string()))?;
            for key in ["cover_ref", "cover_hash", "dominant_color"] {
                if let Some(value) = previous.get(key) {
                    values[key] = value.clone();
                }
            }
            Ok(preference || matches!(plan.cover, CoverChoice::Unavailable))
        }
    }
}

pub async fn apply(db: &Db, plan: &Plan<'_>) -> Result<Applied, Error> {
    let mut tx = db.begin_write().await?;
    let result = apply_on(&mut tx, plan).await?;
    tx.commit().await?;
    Ok(result)
}

/// Let the scanner commit the portable field origins in the same transaction.
pub async fn apply_on(tx: &mut SqliteConnection, plan: &Plan<'_>) -> Result<Applied, Error> {
    let file = read(tx, plan.book_id).await?;
    let work = store::upsert_work(
        tx,
        plan.provider,
        plan.work,
        plan.rating,
        plan.edition_count,
    )
    .await?;
    let edition = match plan.edition {
        Some(e) => Some(store::upsert_edition(tx, work, plan.provider, e).await?),
        None => None,
    };
    let mut authors = Vec::new();
    for (author, photo) in plan.authors.iter().take(MAX_AUTHORS) {
        authors.push(store::upsert_author(tx, plan.provider, author, photo.as_ref(), None).await?);
    }
    store::set_work_authors(tx, work, &authors).await?;

    let offer = offered(plan.work, plan.authors.iter().map(|(a, _)| a));
    let mut values = json!({});
    for row in rows(&file, &offer, plan.mode, plan.norm) {
        if matches!(row.outcome, Outcome::Replaced | Outcome::Added) {
            match row.field {
                Field::Authors => values["authors"] = json!(offer.authors),
                Field::Year => values["year"] = json!(offer.year),
                Field::Description => values["description"] = json!(offer.description),
            }
        }
    }
    let use_cover = apply_cover(tx, plan, &mut values).await?;
    sqlx::query(
        "UPDATE audiobooks SET override_values=?1,
            authors=coalesce(json_extract(?1,'$.authors'),json_extract(file_values,'$.authors'),'[]'),
            year=coalesce(json_extract(?1,'$.year'),json_extract(file_values,'$.year')),
            description=coalesce(json_extract(?1,'$.description'),json_extract(file_values,'$.description'))
         WHERE id=?2")
        .bind(values.to_string()).bind(plan.book_id).execute(&mut *tx).await?;
    sqlx::query("INSERT OR REPLACE INTO audiobook_imports
        (book_id,work_id,edition_id,mode,use_cover,user_id,imported_at) VALUES(?,?,?,?,?,?,unixepoch())")
        .bind(plan.book_id).bind(work).bind(edition)
        .bind(match plan.mode{Mode::Replace=>"replace",Mode::Fill=>"fill"})
        .bind(use_cover).bind(plan.user_id).execute(&mut *tx).await?;
    let linked = super::authors::imported(tx, plan, &authors).await?;
    Ok(Applied {
        linked,
        cover: matches!(plan.cover, CoverChoice::Imported(_)),
        authors,
    })
}

#[cfg(test)]
mod tests;

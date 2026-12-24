//! Shared genres are exact matches. A portrait without an image uses the first title
//! across *all* the author's books, ordered in the listener's language.
use futures_util::TryStreamExt;
use serde::Serialize;
use sqlx::{FromRow, Row};
use utoipa::ToSchema;

use crate::{db::Db, library::Error};

#[derive(Serialize, ToSchema, FromRow)]
pub struct AudiobookTitle {
    pub title: String,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    pub year: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct AudiobookSimilarAuthor {
    pub id: i64,
    pub name: String,
    pub sort_name: Option<String>,
    pub image: Option<String>,
    pub count: i64,
    pub titles: Vec<AudiobookTitle>,
}

pub async fn similar(db: &Db, id: i64) -> Result<Vec<AudiobookSimilarAuthor>, Error> {
    // De-duplicate credits before matching genres. Return no personal fields or descriptions.
    let mut rows = sqlx::query(
        "WITH credits AS (
           SELECT DISTINCT a.id AS person,b.id AS book,b.genre FROM audiobooks b
           JOIN json_each(b.authors) j JOIN audiobook_authors a ON a.name=j.value
           WHERE b.missing_since IS NULL
         ), matches AS (
           SELECT person,count(*) AS shared FROM credits
           WHERE person<>?1 AND genre IN (SELECT genre FROM credits WHERE person=?1 AND genre<>'')
           GROUP BY person
         )
         SELECT a.id,coalesce(a.display_name,a.name) AS name,a.sort_name,a.image_hash,m.shared,
                b.title,b.series,b.series_index,b.year
         FROM matches m JOIN audiobook_authors a ON a.id=m.person
         JOIN credits c ON c.person=m.person JOIN audiobooks b ON b.id=c.book
         ORDER BY a.id,b.added_at DESC,b.id",
    )
    .bind(id)
    .fetch(db.read());
    let mut result = Vec::<AudiobookSimilarAuthor>::new();
    while let Some(row) = rows.try_next().await? {
        let id = row.try_get("id")?;
        let title = AudiobookTitle::from_row(&row)?;
        if let Some(author) = result.last_mut().filter(|a| a.id == id) {
            author.titles.push(title);
        } else {
            result.push(AudiobookSimilarAuthor {
                id,
                name: row.try_get("name")?,
                sort_name: row.try_get("sort_name")?,
                image: row.try_get("image_hash")?,
                count: row.try_get("shared")?,
                titles: vec![title],
            });
        }
    }
    Ok(result)
}

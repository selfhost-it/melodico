//! The music library as the pages of the web app read it: albums, artists, tracks, genres
//! and folders, with what the user did with them (ratings, favorites, disabled tracks, plays). The
//! scan writes the library (`melodico-scanner`); this module only reads it, but for the data of each
//! user. Browsing hides missing tracks and albums without tracks. Health reports include missing
//! tracks. See docs/library-api.md.

pub mod albums;
pub mod artists;
pub mod folders;
pub mod genres;
pub mod health;
pub mod incomplete;
pub mod lyrics;
pub mod page;
pub mod plays;
pub mod tracks;
pub mod user_data;
pub mod waveform;

use serde::Serialize;

use crate::db::Db;

/// Why a request of the library failed.
#[derive(Debug)]
pub enum Error {
    /// The request is not valid: the message says why, for people.
    Invalid(&'static str),
    /// The item does not exist.
    NotFound,
    /// The database failed: the message is for the logs.
    Internal(String),
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Error::Internal(format!("library: {e}"))
    }
}

/// An artist or a genre: its id and the name shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Named {
    pub id: i64,
    pub name: String,
}

/// The mean of `ratings`, from 1 to 5; None for none.
fn average(ratings: &[i64]) -> Option<f64> {
    let sum = i32::try_from(ratings.iter().sum::<i64>()).ok()?;
    let n = i32::try_from(ratings.len()).ok()?;
    (n > 0).then(|| f64::from(sum) / f64::from(n))
}

/// The size of the library, for the header of the Albums page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = LibrarySummary)]
pub struct Summary {
    pub albums: i64,
    /// Main artists of at least one album: those of the Artists page.
    pub artists: i64,
    pub tracks: i64,
    /// The length of every track: the "hours of music".
    pub duration_ms: i64,
}

/// Counts the albums, artists and tracks of the library.
pub async fn summary(db: &Db) -> Result<Summary, Error> {
    let summary = sqlx::query_as!(
        Summary,
        r#"SELECT (SELECT count(*) FROM albums WHERE track_count > 0) AS "albums!: i64",
                  (SELECT count(*) FROM artists WHERE album_count > 0) AS "artists!: i64",
                  count(*) AS "tracks!: i64",
                  coalesce(sum(duration_ms), 0) AS "duration_ms!: i64"
           FROM tracks WHERE missing_since IS NULL"#
    )
    .fetch_one(db.read())
    .await?;
    Ok(summary)
}

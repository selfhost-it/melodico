//! The genres of the library, for the genre chips of the pages.

use serde::Serialize;

use super::Error;
use crate::db::Db;

/// A genre with a present track.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Genre {
    pub id: i64,
    pub name: String,
    /// Albums with a track of the genre: those of the `genre` filter of the albums.
    pub album_count: i64,
    /// Main artists of those albums: those of the `genre` filter of the artists.
    pub artist_count: i64,
    /// Tracks of the genre: those of the `genre` filter of the tracks.
    pub track_count: i64,
}

/// The genres of the present tracks, by name.
pub async fn list(db: &Db) -> Result<Vec<Genre>, Error> {
    let genres = sqlx::query_as!(
        Genre,
        r#"SELECT g.id AS "id!", g.name,
                  (SELECT count(*) FROM album_genres AS ag JOIN albums AS al ON al.id = ag.album_id
                   WHERE ag.genre_id = g.id AND al.track_count > 0) AS "album_count!: i64",
                  (SELECT count(DISTINCT al.album_artist_id) FROM album_genres AS ag
                   JOIN albums AS al ON al.id = ag.album_id
                   WHERE ag.genre_id = g.id AND al.track_count > 0) AS "artist_count!: i64",
                  (SELECT count(*) FROM track_genres AS tg JOIN tracks AS t ON t.id = tg.track_id
                   WHERE tg.genre_id = g.id AND t.missing_since IS NULL) AS "track_count!: i64"
           FROM genres AS g
           WHERE EXISTS (SELECT 1 FROM track_genres AS tg JOIN tracks AS t ON t.id = tg.track_id
                         WHERE tg.genre_id = g.id AND t.missing_since IS NULL)
           ORDER BY lower(g.name), g.id"#
    )
    .fetch_all(db.read())
    .await?;
    Ok(genres)
}

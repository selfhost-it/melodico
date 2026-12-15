//! The page of an album: its tracks by disc, with guests and genres, and what the user did with them.

use std::collections::BTreeMap;

use serde::Serialize;
use sqlx::QueryBuilder;

use crate::color;
use crate::db::Db;
use crate::library::tracks::{self, Track};
use crate::library::{Error, average};

/// A genre of an album.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct AlbumGenre {
    pub id: i64,
    pub name: String,
    /// The genre of the album: the most frequent main genre of its tracks.
    pub primary: bool,
}

/// A disc of the album.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Disc {
    pub number: i64,
    pub tracks: Vec<Track>,
}

/// The page of an album, as a user sees it.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct AlbumPage {
    pub id: i64,
    pub title: String,
    pub artist_id: Option<i64>,
    pub artist: Option<String>,
    pub year: Option<i64>,
    /// ISO 8601, as precise as known: `2024`, `2024-05` or `2024-05-17`.
    pub release_date: Option<String>,
    pub label: Option<String>,
    pub genres: Vec<AlbumGenre>,
    /// The folder of the album, relative to the music folder.
    pub folder: String,
    pub format: Option<String>,
    pub cover_hash: Option<String>,
    pub dominant_color: Option<String>,
    /// `dominant_color` darkened for the "ambient" background behind light text, as in the grid.
    pub ambient_color: Option<String>,
    /// "Durata totale".
    pub duration_ms: i64,
    pub track_count: i64,
    pub disc_count: i64,
    /// The id of the album on Deezer once imported; null if not imported.
    pub deezer_id: Option<i64>,
    /// The rating of the album itself by the user (the one Subsonic apps set), apart from the
    /// average of its tracks.
    pub rating: Option<i64>,
    pub favorite: bool,
    /// "Brani votati": the tracks the user rated.
    pub rated_count: i64,
    /// "Media dei brani": the average rating of the tracks by the user; null if none is rated.
    pub track_rating: Option<f64>,
    pub plays: i64,
    /// Unix seconds; null if never played.
    pub last_played_at: Option<i64>,
    pub discs: Vec<Disc>,
}

/// The page of the album `id` for `user`.
pub async fn album(db: &Db, user: i64, id: i64) -> Result<AlbumPage, Error> {
    let row = sqlx::query!(
        r#"SELECT al.id AS "id!", al.title, al.album_artist_id, ar.name AS "artist?", al.year,
                  al.release_date, al.label, f.path AS folder, al.format_summary, al.cover_hash,
                  al.dominant_color, al.duration_ms, al.track_count, al.disc_count,
                  al.deezer_album_id, r.rating AS "rating?",
                  EXISTS (SELECT 1 FROM favorites WHERE user_id = ?1 AND kind = 'album'
                          AND ref_id = al.id) AS "favorite!: bool"
           FROM albums AS al
           JOIN folders AS f ON f.id = al.folder_id
           LEFT JOIN artists AS ar ON ar.id = al.album_artist_id
           LEFT JOIN ratings AS r ON r.user_id = ?1 AND r.kind = 'album' AND r.ref_id = al.id
           WHERE al.id = ?2 AND al.track_count > 0"#,
        user,
        id
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)?;
    let genres = sqlx::query_as!(
        AlbumGenre,
        r#"SELECT g.id, g.name, ag.is_primary AS "primary: bool"
           FROM album_genres AS ag JOIN genres AS g ON g.id = ag.genre_id
           WHERE ag.album_id = ? ORDER BY ag.is_primary DESC, g.name"#,
        id
    )
    .fetch_all(db.read())
    .await?;
    let mut q = QueryBuilder::new("");
    tracks::select(&mut q, user, "t.id");
    q.push(" AND t.album_id = ").push_bind(id);
    q.push(" ORDER BY coalesce(t.disc_no, 1), t.track_no IS NULL, t.track_no, t.sort_title, t.id");
    let tracks = tracks::fetch(db, q).await?;
    let rated: Vec<i64> = tracks.iter().filter_map(|t| t.rating).collect();
    let mut discs: BTreeMap<i64, Vec<Track>> = BTreeMap::new();
    let (mut plays, mut last_played_at) = (0, None);
    for track in tracks {
        plays += track.plays;
        last_played_at = last_played_at.max(track.last_played_at);
        discs.entry(track.disc).or_default().push(track);
    }
    Ok(AlbumPage {
        id: row.id,
        title: row.title,
        artist_id: row.album_artist_id,
        artist: row.artist,
        year: row.year,
        release_date: row.release_date,
        label: row.label,
        genres,
        folder: row.folder,
        format: row.format_summary,
        cover_hash: row.cover_hash,
        ambient_color: row.dominant_color.as_deref().and_then(color::ambient_hex),
        dominant_color: row.dominant_color,
        duration_ms: row.duration_ms,
        track_count: row.track_count,
        disc_count: row.disc_count,
        deezer_id: row.deezer_album_id,
        rating: row.rating,
        favorite: row.favorite,
        rated_count: i64::try_from(rated.len()).unwrap_or(i64::MAX),
        track_rating: average(&rated),
        plays,
        last_played_at,
        discs: discs
            .into_iter()
            .map(|(number, tracks)| Disc { number, tracks })
            .collect(),
    })
}

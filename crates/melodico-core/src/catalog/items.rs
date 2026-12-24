//! Songs, albums and artists by id, as a user sees them.

use std::collections::HashMap;

use sqlx::{FromRow, SqliteConnection};

use super::{iso, present_artist};
use crate::db::Db;
use crate::library::tracks::credits;
use crate::library::{Error, Named};

/// A present track.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Song {
    pub id: i64,
    pub album_id: i64,
    pub album: String,
    /// The main artist of the album.
    pub album_artist_id: Option<i64>,
    pub album_artist: Option<String>,
    pub title: String,
    /// From 1.
    pub disc: i64,
    pub number: Option<i64>,
    /// The year of the track, else that of its album.
    pub year: Option<i64>,
    pub duration_ms: i64,
    pub file_size: i64,
    /// Kilobits per second.
    pub bitrate: Option<i64>,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub channels: Option<i64>,
    /// As the scan names it: `flac`, `mp3`, `mp4`…
    pub container: String,
    /// Relative to the music folder.
    pub path: String,
    /// When the scan found it, ISO 8601.
    pub created: String,
    /// The album has a cover.
    pub cover: bool,
    /// The rating of the user, 1 to 5.
    pub rating: Option<i64>,
    /// When the user made it a favorite, ISO 8601.
    pub starred: Option<String>,
    pub plays: i64,
    /// The last play of the user, ISO 8601.
    pub played: Option<String>,
    /// The main artists, in the order of the tags.
    #[sqlx(skip)]
    pub artists: Vec<Named>,
    #[sqlx(skip)]
    pub guests: Vec<Named>,
    /// The main genre first.
    #[sqlx(skip)]
    pub genres: Vec<Named>,
}

/// An album with a present track.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Album {
    pub id: i64,
    pub title: String,
    /// The main artist.
    pub artist_id: Option<i64>,
    pub artist: Option<String>,
    pub year: Option<i64>,
    /// The genre of the album.
    pub genre: Option<String>,
    pub cover: bool,
    pub songs: i64,
    pub duration_ms: i64,
    pub created: String,
    pub compilation: bool,
    /// The rating of the album itself by the user.
    pub rating: Option<i64>,
    pub starred: Option<String>,
    /// The plays by the user of its tracks.
    pub plays: i64,
    pub played: Option<String>,
    /// Every genre of its tracks, the genre of the album first.
    #[sqlx(skip)]
    pub genres: Vec<String>,
}

/// An artist the library shows.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Artist {
    pub id: i64,
    pub name: String,
    /// The albums of which it is the main artist.
    pub albums: i64,
    /// It has an image.
    pub image: bool,
    pub rating: Option<i64>,
    pub starred: Option<String>,
}

const SONGS: &str = concat!(
    "SELECT t.id, t.album_id, al.title AS album, al.album_artist_id, aa.name AS album_artist,
            t.title, coalesce(t.disc_no, 1) AS disc, t.track_no AS number,
            coalesce(t.year, al.year) AS year, t.duration_ms, t.file_size, t.bitrate,
            t.sample_rate, t.bit_depth, t.channels, t.container, t.path, ",
    iso!("t.added_at"),
    " AS created, al.cover_hash IS NOT NULL AS cover, r.rating, ",
    iso!("f.created_at"),
    " AS starred, coalesce(s.play_count, 0) AS plays, ",
    iso!("s.last_played_at"),
    " AS played
     FROM json_each(?1) AS ids CROSS JOIN tracks AS t ON t.id = ids.value
     JOIN albums AS al ON al.id = t.album_id
     LEFT JOIN artists AS aa ON aa.id = al.album_artist_id
     LEFT JOIN ratings AS r ON r.kind = 'track' AND r.ref_id = t.id AND r.user_id = ?2
     LEFT JOIN favorites AS f ON f.kind = 'track' AND f.ref_id = t.id AND f.user_id = ?2
     LEFT JOIN play_stats AS s ON s.track_id = t.id AND s.user_id = ?2
     WHERE t.missing_since IS NULL ORDER BY ids.key"
);

// The CROSS JOINs keep the order ids, tracks, plays: SQLite otherwise reads every play of the user
// once per album, seconds for a page of 500.
const ALBUMS: &str = concat!(
    "WITH up AS (
         SELECT t.album_id, sum(s.play_count) AS plays, max(s.last_played_at) AS last
         FROM json_each(?1) AS ids CROSS JOIN tracks AS t ON t.album_id = ids.value
         CROSS JOIN play_stats AS s ON s.track_id = t.id AND s.user_id = ?2
         WHERE t.missing_since IS NULL GROUP BY t.album_id)
     SELECT al.id, al.title, al.album_artist_id AS artist_id, ar.name AS artist, al.year,
            g.name AS genre, al.cover_hash IS NOT NULL AS cover, al.track_count AS songs,
            al.duration_ms, ",
    iso!("al.added_at"),
    " AS created, al.is_compilation AS compilation, r.rating, ",
    iso!("f.created_at"),
    " AS starred, coalesce(up.plays, 0) AS plays, ",
    iso!("up.last"),
    " AS played
     FROM json_each(?1) AS ids CROSS JOIN albums AS al ON al.id = ids.value
     LEFT JOIN artists AS ar ON ar.id = al.album_artist_id
     LEFT JOIN genres AS g ON g.id = al.genre_primary_id
     LEFT JOIN ratings AS r ON r.kind = 'album' AND r.ref_id = al.id AND r.user_id = ?2
     LEFT JOIN favorites AS f ON f.kind = 'album' AND f.ref_id = al.id AND f.user_id = ?2
     LEFT JOIN up ON up.album_id = al.id
     WHERE al.track_count > 0 ORDER BY ids.key"
);

const ARTISTS: &str = concat!(
    "SELECT ar.id, ar.name, ar.album_count AS albums, ar.image_ref IS NOT NULL AS image,
            r.rating, ",
    iso!("f.created_at"),
    " AS starred
     FROM json_each(?1) AS ids CROSS JOIN artists AS ar ON ar.id = ids.value
     LEFT JOIN ratings AS r ON r.kind = 'artist' AND r.ref_id = ar.id AND r.user_id = ?2
     LEFT JOIN favorites AS f ON f.kind = 'artist' AND f.ref_id = ar.id AND f.user_id = ?2
     WHERE ",
    present_artist!(),
    " ORDER BY ids.key"
);

fn json(ids: &[i64]) -> String {
    serde_json::to_string(ids).expect("ids serialize")
}

/// The songs `ids` that are present, in that order, as `user` sees them.
pub async fn songs(db: &Db, user: i64, ids: &[i64]) -> Result<Vec<Song>, Error> {
    let mut conn = db.read().acquire().await?;
    songs_on(&mut conn, user, ids).await
}

/// Deliver present songs in order, one batch at a time. When the page spans
/// several batches, keep the same snapshot of tracks and credits throughout.
pub async fn song_batches(
    db: &Db,
    user: i64,
    ids: &[i64],
    mut consume: impl FnMut(Vec<Song>),
) -> Result<(), Error> {
    const BATCH: usize = 512;
    if ids.is_empty() {
        consume(Vec::new());
    } else if ids.len() <= BATCH {
        consume(songs(db, user, ids).await?);
    } else {
        let _permit = db.large_read_permit().await;
        let mut tx = db.read().begin().await?;
        for chunk in ids.chunks(BATCH) {
            consume(songs_on(&mut tx, user, chunk).await?);
        }
        tx.commit().await?;
    }
    Ok(())
}

async fn songs_on(conn: &mut SqliteConnection, user: i64, ids: &[i64]) -> Result<Vec<Song>, Error> {
    let mut songs: Vec<Song> = sqlx::query_as(SONGS)
        .bind(json(ids))
        .bind(user)
        .fetch_all(&mut *conn)
        .await?;
    let credits = credits(conn, ids).await?;
    // A song may come more than once, as in a playlist.
    for song in &mut songs {
        let found = credits.get(&song.id).cloned().unwrap_or_default();
        (song.artists, song.guests, song.genres) = (found.artists, found.guests, found.genres);
    }
    Ok(songs)
}

/// The albums `ids` with a present track, in that order, as `user` sees them.
pub async fn albums(db: &Db, user: i64, ids: &[i64]) -> Result<Vec<Album>, Error> {
    let mut albums: Vec<Album> = sqlx::query_as(ALBUMS)
        .bind(json(ids))
        .bind(user)
        .fetch_all(db.read())
        .await?;
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT ag.album_id, g.name FROM album_genres AS ag JOIN genres AS g ON g.id = ag.genre_id
         WHERE ag.album_id IN (SELECT value FROM json_each(?))
         ORDER BY ag.album_id, ag.is_primary DESC, g.name",
    )
    .bind(json(ids))
    .fetch_all(db.read())
    .await?;
    let mut genres: HashMap<i64, Vec<String>> = HashMap::new();
    for (album, name) in rows {
        genres.entry(album).or_default().push(name);
    }
    for album in &mut albums {
        album.genres = genres.remove(&album.id).unwrap_or_default();
    }
    Ok(albums)
}

/// The artists `ids` that the library shows, in that order, as `user` sees them.
pub async fn artists(db: &Db, user: i64, ids: &[i64]) -> Result<Vec<Artist>, Error> {
    Ok(sqlx::query_as(ARTISTS)
        .bind(json(ids))
        .bind(user)
        .fetch_all(db.read())
        .await?)
}

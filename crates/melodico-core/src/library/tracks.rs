//! The tracks as the lists of the library show them: with their artists, guests and genres, and
//! what the user did with them.

mod list;

use std::collections::HashMap;

use serde::Serialize;
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection};

use super::{Error, Named};
use crate::db::Db;

pub(crate) use list::ARTIST;
pub use list::{QualityClass, TrackQuery, TrackSort, count, list};

/// The audio format of a track.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, FromRow, utoipa::ToSchema)]
pub struct Quality {
    /// For example `flac` or `mp3`.
    pub codec: String,
    /// Kilobits per second.
    pub bitrate: Option<i64>,
    /// Hertz.
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub lossless: bool,
    /// High resolution: more than 16 bits or 48 kHz.
    pub hires: bool,
}

/// `ReplayGain` tags of the original file. Each value is null if missing or invalid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct ReplayGain {
    /// Track gain in dB relative to -18 LUFS.
    #[schema(required = true)]
    pub track_gain: Option<f64>,
    /// Peak sample amplitude of the track, on a linear scale.
    #[schema(required = true)]
    pub track_peak: Option<f64>,
    /// Album gain in dB relative to -18 LUFS.
    #[schema(required = true)]
    pub album_gain: Option<f64>,
    /// Peak sample amplitude of the album, on a linear scale.
    #[schema(required = true)]
    pub album_peak: Option<f64>,
}

/// A track, as a user sees it.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct Track {
    pub id: i64,
    /// The disc, from 1.
    pub disc: i64,
    /// The number on its disc.
    pub number: Option<i64>,
    pub title: String,
    pub album_id: i64,
    pub album: String,
    /// The hash of the cover of the album, for `v` in its URL; null without a cover.
    pub cover_hash: Option<String>,
    /// The year of the track, else that of its album.
    pub year: Option<i64>,
    /// When the scan found it, in Unix seconds.
    pub added_at: i64,
    /// The main artists, in the order of the tags.
    #[sqlx(skip)]
    pub artists: Vec<Named>,
    /// The guests ("feat.").
    #[sqlx(skip)]
    pub guests: Vec<Named>,
    /// The genres, the main one first.
    #[sqlx(skip)]
    pub genres: Vec<Named>,
    pub duration_ms: i64,
    pub file_size: i64,
    #[sqlx(flatten)]
    pub quality: Quality,
    #[sqlx(flatten)]
    pub replay_gain: ReplayGain,
    /// The rating of the user, 1 to 5; null if not rated.
    pub rating: Option<i64>,
    pub favorite: bool,
    /// Disabled by the user: not played for the user.
    pub disabled: bool,
    /// The plays of the user.
    pub plays: i64,
    /// Unix seconds; null if never played.
    pub last_played_at: Option<i64>,
}

const COLUMNS: &str = "SELECT t.id, coalesce(t.disc_no, 1) AS disc, t.track_no AS number, t.title,
           t.album_id, al.title AS album, al.cover_hash, coalesce(t.year, al.year) AS year, t.added_at,
           t.duration_ms, t.file_size, t.codec, t.bitrate, t.sample_rate, t.bit_depth,
           t.is_lossless AS lossless, t.is_hires AS hires, r.rating,
           coalesce(json_extract(t.override_values, '$.replay_gain.track_gain'),
                    json_extract(t.file_tags, '$.replay_gain.track_gain')) AS track_gain,
           coalesce(json_extract(t.override_values, '$.replay_gain.track_peak'),
                    json_extract(t.file_tags, '$.replay_gain.track_peak')) AS track_peak,
           coalesce(json_extract(t.override_values, '$.replay_gain.album_gain'),
                    json_extract(t.file_tags, '$.replay_gain.album_gain')) AS album_gain,
           coalesce(json_extract(t.override_values, '$.replay_gain.album_peak'),
                    json_extract(t.file_tags, '$.replay_gain.album_peak')) AS album_peak,
           f.ref_id IS NOT NULL AS favorite, d.track_id IS NOT NULL AS disabled,
           coalesce(s.play_count, 0) AS plays, s.last_played_at, ";
// The main artist and the genre of the album are for the sorts: SQLite leaves out a LEFT JOIN on a
// primary key when the query reads nothing from it.
const FROM: &str = " AS sort_key
    FROM tracks AS t
    JOIN albums AS al ON al.id = t.album_id
    LEFT JOIN artists AS aa ON aa.id = al.album_artist_id
    LEFT JOIN genres AS ag ON ag.id = al.genre_primary_id";
const RATINGS: &str = "ratings AS r ON r.kind = 'track' AND r.ref_id = t.id AND r.user_id = ";
const FAVORITES: &str = "favorites AS f ON f.kind = 'track' AND f.ref_id = t.id AND f.user_id = ";
const DISABLED: &str = "disabled_tracks AS d ON d.track_id = t.id AND d.user_id = ";
const PLAYS: &str = "play_stats AS s ON s.track_id = t.id AND s.user_id = ";

/// Adds the tracks that are not missing, as `user` sees them, with `key` as their `sort_key`.
/// The query ends with a `WHERE`: add conditions with `AND`.
pub(crate) fn select(q: &mut QueryBuilder<Sqlite>, user: i64, key: &'static str) {
    q.push(COLUMNS).push(key);
    from(q, user);
}

/// [`select`] with only the columns `id` and `sort_key`: what a sort or a count of every track
/// needs, without the cost of the other columns.
pub(crate) fn select_ids(q: &mut QueryBuilder<Sqlite>, user: i64, key: &'static str) {
    q.push("SELECT t.id, ").push(key);
    from(q, user);
}

/// The tables of a track as `user` sees it, after the columns; see [`select`].
pub(crate) fn from(q: &mut QueryBuilder<Sqlite>, user: i64) {
    q.push(FROM);
    for join in [RATINGS, FAVORITES, DISABLED, PLAYS] {
        q.push(" LEFT JOIN ").push(join).push_bind(user);
    }
    q.push(" WHERE t.missing_since IS NULL");
}

/// The tracks of `q`, a query of [`select`], with their artists and genres.
pub(crate) async fn fetch(db: &Db, mut q: QueryBuilder<Sqlite>) -> Result<Vec<Track>, Error> {
    let mut tracks = q.build_query_as::<Track>().fetch_all(db.read()).await?;
    credit(db, &mut tracks).await?;
    Ok(tracks)
}

/// The tracks `ids` that are not missing, as `user` sees them, by id.
pub async fn by_ids(db: &Db, user: i64, ids: &[i64]) -> Result<HashMap<i64, Track>, Error> {
    by_ids_on(&mut *db.read().acquire().await?, user, ids).await
}

pub(crate) async fn by_ids_on(
    conn: &mut SqliteConnection,
    user: i64,
    ids: &[i64],
) -> Result<HashMap<i64, Track>, Error> {
    let mut q = QueryBuilder::new("");
    select(&mut q, user, "0");
    q.push(" AND t.id IN (SELECT value FROM json_each(")
        .push_bind(serde_json::to_string(ids).expect("ids serialize"))
        .push("))");
    let mut tracks = q.build_query_as::<Track>().fetch_all(&mut *conn).await?;
    credit_on(conn, &mut tracks).await?;
    Ok(tracks.into_iter().map(|t| (t.id, t)).collect())
}

/// The main artists, the guests and the genres of a track.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Credits {
    pub artists: Vec<Named>,
    pub guests: Vec<Named>,
    pub genres: Vec<Named>,
}

/// Fills in the artists, guests and genres of `tracks`.
pub(crate) async fn credit(db: &Db, tracks: &mut [Track]) -> Result<(), Error> {
    credit_on(&mut *db.read().acquire().await?, tracks).await
}

async fn credit_on(conn: &mut SqliteConnection, tracks: &mut [Track]) -> Result<(), Error> {
    let ids: Vec<i64> = tracks.iter().map(|t| t.id).collect();
    let mut credits = credits(conn, &ids).await?;
    for track in tracks {
        let found = credits.remove(&track.id).unwrap_or_default();
        (track.artists, track.guests, track.genres) = (found.artists, found.guests, found.genres);
    }
    Ok(())
}

/// The credits of the tracks `ids`, by track id; a track without any has none.
pub(crate) async fn credits(
    conn: &mut SqliteConnection,
    ids: &[i64],
) -> Result<HashMap<i64, Credits>, Error> {
    let ids = serde_json::to_string(ids).expect("ids serialize");
    let artists = sqlx::query!(
        r#"SELECT ta.track_id, ar.id, ar.name, ta.role = 'featured' AS "guest!: bool"
           FROM track_artists AS ta JOIN artists AS ar ON ar.id = ta.artist_id
           WHERE ta.track_id IN (SELECT value FROM json_each(?))
           ORDER BY ta.position"#,
        ids
    )
    .fetch_all(&mut *conn)
    .await?;
    let genres = sqlx::query!(
        r#"SELECT tg.track_id, g.id, g.name
           FROM track_genres AS tg JOIN genres AS g ON g.id = tg.genre_id
           WHERE tg.track_id IN (SELECT value FROM json_each(?))
           ORDER BY tg.position"#,
        ids
    )
    .fetch_all(conn)
    .await?;
    let mut at: HashMap<i64, Credits> = HashMap::new();
    for a in artists {
        let track = at.entry(a.track_id).or_default();
        let list = if a.guest {
            &mut track.guests
        } else {
            &mut track.artists
        };
        list.push(Named {
            id: a.id,
            name: a.name,
        });
    }
    for g in genres {
        at.entry(g.track_id).or_default().genres.push(Named {
            id: g.id,
            name: g.name,
        });
    }
    Ok(at)
}

/// The file of a track: where it is in the music folder, its container, its audio, and what names
/// it in a download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackFile {
    /// Relative to the music folder.
    pub path: String,
    /// As the scan names it: `flac`, `mp3`, `mp4`…
    pub container: String,
    /// As the scan read it.
    pub duration_ms: i64,
    /// As the scan names it: `flac`, `mp3`, `opus`…
    pub codec: String,
    /// Kilobits per second, when the scan knows it.
    pub bitrate: Option<i64>,
    pub lossless: bool,
    /// The disc, from 1.
    pub disc: i64,
    /// The number on its disc.
    pub number: Option<i64>,
    pub title: String,
}

/// The file of the track `id`: `NotFound` when the track is unknown or missing. A track the user
/// disabled still has its file: "Disattiva" only keeps it out of the queues.
pub async fn file(db: &Db, id: i64) -> Result<TrackFile, Error> {
    sqlx::query_as!(
        TrackFile,
        r#"SELECT path, container, duration_ms, codec, bitrate, is_lossless AS "lossless: bool",
                  coalesce(disc_no, 1) AS "disc!: i64", track_no AS number, title
           FROM tracks WHERE id = ? AND missing_since IS NULL"#,
        id
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)
}

/// The files of an album, to download it whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumFiles {
    /// The album artist; none for an album of several artists.
    pub artist: Option<String>,
    pub title: String,
    /// The tracks that are not missing, by disc and number; disabled tracks too.
    pub tracks: Vec<TrackFile>,
}

/// The files of the album `id`: `NotFound` when the album is unknown or has no track left.
pub async fn album_files(db: &Db, id: i64) -> Result<AlbumFiles, Error> {
    let album = sqlx::query!(
        r#"SELECT al.title, ar.name AS "artist?" FROM albums AS al
           LEFT JOIN artists AS ar ON ar.id = al.album_artist_id WHERE al.id = ?"#,
        id
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)?;
    let tracks = sqlx::query_as!(
        TrackFile,
        r#"SELECT path, container, duration_ms, codec, bitrate, is_lossless AS "lossless: bool",
                  coalesce(disc_no, 1) AS "disc!: i64", track_no AS number, title
           FROM tracks WHERE album_id = ? AND missing_since IS NULL
           ORDER BY coalesce(disc_no, 1), track_no, sort_title, id"#,
        id
    )
    .fetch_all(db.read())
    .await?;
    if tracks.is_empty() {
        return Err(Error::NotFound);
    }
    Ok(AlbumFiles {
        artist: album.artist,
        title: album.title,
        tracks,
    })
}

#[cfg(test)]
mod tests;

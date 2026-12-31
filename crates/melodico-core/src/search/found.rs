//! The results of a search, by kind, the best first: an exact match, then a prefix, then a
//! substring; on a tie, what the user played most, then the name.

use crate::metrics::Sql;
use serde::Serialize;
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, QueryBuilder, Sqlite};

use super::{Kind, push_hits};
use crate::db::Db;

/// What a search found: one list per kind, each at most the limit long.
#[derive(Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Found {
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
}

#[derive(Debug, PartialEq, Eq, Serialize, FromRow, utoipa::ToSchema)]
#[schema(as = SearchAlbum)]
pub struct Album {
    pub id: i64,
    pub title: String,
    pub artist_id: Option<i64>,
    pub artist: Option<String>,
    pub year: Option<i64>,
    /// The hash of its cover, for `v` in its URL; null without a cover.
    pub cover_hash: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, FromRow, utoipa::ToSchema)]
#[schema(as = SearchArtist)]
pub struct Artist {
    pub id: i64,
    pub name: String,
    pub album_count: i64,
    /// The version of the picture of the artist, for `v` in its URL; null without a picture.
    pub image: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, FromRow, utoipa::ToSchema)]
#[schema(as = SearchTrack)]
pub struct Track {
    pub id: i64,
    pub title: String,
    /// The main artist.
    pub artist: Option<String>,
    pub album_id: i64,
    pub album: String,
    pub duration_ms: i64,
    /// The hash of the cover of its album; null without a cover.
    pub cover_hash: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, FromRow, utoipa::ToSchema)]
#[schema(as = SearchPlaylist)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    /// The hash of its cover; null while it has none.
    pub cover_hash: Option<String>,
}

/// Searches `query` among the items of `kinds` that `user` can see: present tracks, albums with
/// present tracks, artists of present tracks, the user's playlists and the shared ones. At most
/// `limit` items per kind.
pub async fn find(
    db: &Db,
    user: i64,
    query: &str,
    kinds: &[Kind],
    limit: i64,
) -> sqlx::Result<Found> {
    let _operation = Sql::Search.operation();
    let wants = |kind| kinds.contains(&kind);
    // The kinds at the same time, each on a connection of its own.
    let (albums, artists, tracks, playlists) = tokio::try_join!(
        ranked(db, wants(Kind::Album), albums(user, query, limit)),
        ranked(db, wants(Kind::Artist), artists(user, query, limit)),
        ranked(db, wants(Kind::Track), tracks(user, query, limit)),
        ranked(db, wants(Kind::Playlist), playlists(user, query, limit)),
    )?;
    Ok(Found {
        albums,
        artists,
        tracks,
        playlists,
    })
}

/// The rows of `q`, none if `wanted` is false or `q` is `None` (an empty query).
async fn ranked<T>(db: &Db, wanted: bool, q: Option<QueryBuilder<Sqlite>>) -> sqlx::Result<Vec<T>>
where
    T: for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
{
    match q {
        Some(mut q) if wanted => {
            Sql::Search
                .query(
                    q.build_query_as()
                        .fetch_all(&mut *db.read().acquire().await?),
                )
                .await
        }
        _ => Ok(Vec::new()),
    }
}

// Each query reads the hits (`h`) of `push_hits` first, and CROSS JOIN keeps that order of the loops:
// a scan of the library with the hits inside would match the query once per item. The plays of an
// album or an artist start from its tracks, not from every play of the user. The hits stay in SQLite:
// a query can match tens of thousands of tracks.

/// `start`, the hits of `query` among the items of `kind` as `h`, then `rest`; `None` for an
/// empty query.
fn with_hits(
    start: &str,
    kind: Kind,
    query: &str,
    rest: impl FnOnce(&mut QueryBuilder<Sqlite>),
) -> Option<QueryBuilder<Sqlite>> {
    let mut q = QueryBuilder::new(start);
    q.push(" FROM (");
    if !push_hits(&mut q, kind, query) {
        return None;
    }
    q.push(") h");
    rest(&mut q);
    Some(q)
}

fn albums(user: i64, query: &str, limit: i64) -> Option<QueryBuilder<Sqlite>> {
    let columns = "SELECT a.id, a.title, a.album_artist_id AS artist_id, ar.name AS artist, a.year,
                   a.cover_hash";
    with_hits(columns, Kind::Album, query, |q| {
        q.push(
            " CROSS JOIN albums a ON a.id = h.id
              LEFT JOIN artists ar ON ar.id = a.album_artist_id
              WHERE a.track_count > 0
              ORDER BY h.how,
                       (SELECT coalesce(SUM(ps.play_count), 0)
                        FROM tracks t CROSS JOIN play_stats ps ON ps.track_id = t.id AND ps.user_id = ",
        )
        .push_bind(user)
        .push(
            " WHERE t.album_id = a.id AND t.missing_since IS NULL) DESC,
                       a.sort_title, a.id
              LIMIT ",
        )
        .push_bind(limit);
    })
}

fn artists(user: i64, query: &str, limit: i64) -> Option<QueryBuilder<Sqlite>> {
    with_hits(
        "SELECT ar.id, ar.name, ar.album_count, ar.image_ref AS image",
        Kind::Artist,
        query,
        |q| {
            q.push(
                " CROSS JOIN artists ar ON ar.id = h.id
              WHERE ar.album_count > 0 OR ar.track_count > 0 OR ar.featured_count > 0
              ORDER BY h.how,
                       (SELECT coalesce(SUM(ps.play_count), 0)
                        FROM track_artists ta
                        CROSS JOIN tracks t ON t.id = ta.track_id AND t.missing_since IS NULL
                        CROSS JOIN play_stats ps ON ps.track_id = ta.track_id AND ps.user_id = ",
            )
            .push_bind(user)
            .push(
                " WHERE ta.artist_id = ar.id) DESC,
                       ar.sort_name, ar.id
              LIMIT ",
            )
            .push_bind(limit);
        },
    )
}

/// The playlists of `user` and the shared ones: on a tie, by name.
fn playlists(user: i64, query: &str, limit: i64) -> Option<QueryBuilder<Sqlite>> {
    with_hits(
        "SELECT p.id, p.name, p.cover_hash",
        Kind::Playlist,
        query,
        |q| {
            q.push(" CROSS JOIN playlists p ON p.id = h.id WHERE p.owner_id = ")
                .push_bind(user)
                .push(" OR p.shared = 1 ORDER BY h.how, p.name, p.id LIMIT ")
                .push_bind(limit);
        },
    )
}

// `top` ranks the matching tracks by what the ranking needs; only the tracks it keeps get their artist
// and album.
fn tracks(user: i64, query: &str, limit: i64) -> Option<QueryBuilder<Sqlite>> {
    let mut q = QueryBuilder::new(
        "SELECT t.id, t.title,
                (SELECT ar.name FROM track_artists ta JOIN artists ar ON ar.id = ta.artist_id
                 WHERE ta.track_id = t.id AND ta.role = 'primary'
                 ORDER BY ta.position LIMIT 1) AS artist,
                t.album_id, a.title AS album, t.duration_ms, a.cover_hash
         FROM (SELECT t.id, h.how, t.sort_title,
                      (SELECT coalesce(ps.play_count, 0) FROM play_stats ps
                       WHERE ps.track_id = t.id AND ps.user_id = ",
    );
    q.push_bind(user).push(") AS plays FROM (");
    if !push_hits(&mut q, Kind::Track, query) {
        return None;
    }
    q.push(
        ") h
               CROSS JOIN tracks t ON t.id = h.id
               WHERE t.missing_since IS NULL
               ORDER BY h.how, plays DESC, t.sort_title, t.id
               LIMIT ",
    )
    .push_bind(limit)
    .push(
        ") top
         CROSS JOIN tracks t ON t.id = top.id
         JOIN albums a ON a.id = t.album_id
         ORDER BY top.how, top.plays DESC, top.sort_title, top.id",
    );
    Some(q)
}

#[cfg(test)]
mod tests;

//! Library totals, album of the month, recent albums and the last scan's additions for Home.

use std::collections::HashMap;

use serde::Serialize;

use crate::color;
use crate::db::Db;
use crate::library::Error;

/// An album on the Home.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct HomeAlbum {
    pub id: i64,
    pub title: String,
    /// The main artist; null for none.
    pub artist_id: Option<i64>,
    pub artist: Option<String>,
    /// The hash of the cover, which changes with it; null without a cover.
    pub cover_hash: Option<String>,
    /// `#rrggbb`.
    pub dominant_color: Option<String>,
    /// Cover color darkened for backgrounds behind light text.
    pub ambient_color: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub format: Option<String>,
    pub track_count: i64,
    /// When the scan found it, in Unix seconds: "aggiunto 2 giorni fa".
    pub added_at: i64,
}

/// "Album del mese".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct MonthAlbum {
    #[serde(flatten)]
    pub album: HomeAlbum,
    /// The plays of its tracks by the user this month.
    pub plays: i64,
}

/// For the welcome line: "Hai 3 album nuovi dall'ultima scansione".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Welcome {
    /// The albums that the last scan that ended well added.
    pub new_albums: i64,
}

/// Albums with tracks and totals over present tracks in the music library.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct LibraryTotals {
    pub albums: i64,
    pub tracks: i64,
    pub duration_ms: i64,
    pub lossless_percent: i64,
}

pub(super) async fn totals(db: &Db) -> Result<LibraryTotals, Error> {
    let row = sqlx::query!(
        r#"SELECT (SELECT count(*) FROM albums WHERE track_count > 0) AS "albums!: i64",
                  count(*) AS "tracks!: i64", coalesce(sum(duration_ms), 0) AS "duration!: i64",
                  coalesce(sum(is_lossless), 0) AS "lossless!: i64"
           FROM tracks INDEXED BY tracks_home_totals WHERE missing_since IS NULL"#
    )
    .fetch_one(db.read())
    .await?;
    Ok(LibraryTotals {
        albums: row.albums,
        tracks: row.tracks,
        duration_ms: row.duration,
        lossless_percent: if row.tracks == 0 {
            0
        } else {
            (200 * row.lossless + row.tracks) / (2 * row.tracks)
        },
    })
}

/// The ids of the `limit` albums added last.
pub(super) async fn added(db: &Db, limit: i64, since: i64) -> Result<Vec<i64>, Error> {
    let ids = sqlx::query_scalar!(
        r#"SELECT id AS "id!: i64" FROM albums WHERE track_count > 0 AND added_at >= ?
           ORDER BY added_at DESC, id DESC LIMIT ?"#,
        since,
        limit
    )
    .fetch_all(db.read())
    .await?;
    Ok(ids)
}

/// The albums `ids` that have a present track, by id.
pub(super) async fn albums(db: &Db, ids: &[i64]) -> Result<HashMap<i64, HomeAlbum>, Error> {
    let ids = serde_json::to_string(ids).map_err(|e| Error::Internal(format!("home: {e}")))?;
    let rows = sqlx::query!(
        r#"SELECT al.id AS "id!: i64", al.title AS "title!: String",
                  al.album_artist_id AS "artist_id?: i64", ar.name AS "artist?: String",
                  al.cover_hash AS "cover_hash?: String",
                  al.dominant_color AS "dominant_color?: String",
                  g.name AS "genre?: String", al.year AS "year?: i64", al.format_summary AS "format?: String",
                  al.track_count AS "track_count!: i64", al.added_at AS "added_at!: i64"
           FROM json_each(?1) AS ids CROSS JOIN albums AS al ON al.id = ids.value
           LEFT JOIN artists AS ar ON ar.id = al.album_artist_id
           LEFT JOIN genres AS g ON g.id = al.genre_primary_id
           WHERE al.track_count > 0"#,
        ids
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let album = HomeAlbum {
                id: row.id,
                title: row.title,
                artist_id: row.artist_id,
                artist: row.artist,
                cover_hash: row.cover_hash,
                ambient_color: row.dominant_color.as_deref().and_then(color::ambient_hex),
                dominant_color: row.dominant_color,
                genre: row.genre,
                year: row.year,
                format: row.format,
                track_count: row.track_count,
                added_at: row.added_at,
            };
            (album.id, album)
        })
        .collect())
}

/// The albums added since the start of the last scan that ended well; none before a scan.
pub(super) async fn welcome(db: &Db) -> Result<Welcome, Error> {
    let new_albums = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!: i64" FROM albums
           WHERE track_count > 0 AND added_at >= (
               SELECT started_at FROM jobs WHERE kind = 'scan' AND state = 'done'
               ORDER BY id DESC LIMIT 1)"#
    )
    .fetch_one(db.read())
    .await?;
    Ok(Welcome { new_albums })
}

#[cfg(test)]
mod tests;

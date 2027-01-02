//! The files of an album, for matching them with the tracks of a Deezer album, and the
//! values they give it, for the preview of an import.

use super::detail::{AlbumGenre, AlbumPage};
use crate::db::Db;
use crate::library::Error;

/// A present file of an album.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct AlbumFile {
    /// The id of its track.
    pub id: i64,
    /// Relative to the music folder.
    pub path: String,
    pub fingerprint: String,
    pub file_mtime: i64,
    pub recording: Option<String>,
    pub isrc: Option<String>,
    /// The title of the track; none when the file has no title tag, and the title comes from its name.
    pub title: Option<String>,
    /// From 1.
    pub disc: i64,
    pub number: Option<i64>,
    pub duration_ms: i64,
}

/// The present files of the album `id`, in the order of its page; `NotFound` without any.
pub async fn files(db: &mut sqlx::SqliteConnection, id: i64) -> Result<Vec<AlbumFile>, Error> {
    let files = sqlx::query_as!(
        AlbumFile,
        r#"SELECT id AS "id!", path, fingerprint, file_mtime,
                  json_extract(file_tags, '$.musicbrainz.recording') AS "recording?: String",
                  json_extract(file_tags, '$.isrc') AS "isrc?: String",
                  CASE WHEN json_extract(file_tags, '$.title') IS NULL THEN NULL ELSE title END
                      AS "title?: String",
                  coalesce(disc_no, 1) AS "disc!: i64", track_no AS number, duration_ms
           FROM tracks
           WHERE album_id = ? AND missing_since IS NULL
           ORDER BY coalesce(disc_no, 1), track_no IS NULL, track_no, sort_title, id"#,
        id
    )
    .fetch_all(db)
    .await?;
    if files.is_empty() {
        return Err(Error::NotFound);
    }
    Ok(files)
}

/// Gives `album` the values of its files where an import (`override_values`) changed them: title,
/// artist, year, release date, label and genres. A new import first takes back the earlier one, so
/// both the preview and the import calculate the prospective overrides from these values.
pub async fn from_files(db: &Db, album: &mut AlbumPage) -> Result<(), Error> {
    let row = sqlx::query!(
        r#"SELECT json_extract(a.file_values, '$.title') AS "title?: String",
                  json_extract(a.file_values, '$.year') AS "year?: i64",
                  json_extract(a.file_values, '$.release_date') AS "release_date?: String",
                  json_extract(a.file_values, '$.label') AS "label?: String",
                  ar.id AS "artist_id?: i64", ar.name AS "artist?: String"
           FROM albums AS a
           LEFT JOIN artists AS ar ON ar.id = json_extract(a.file_values, '$.album_artist_id')
           WHERE a.id = ? AND a.override_values != '{}'"#,
        album.id
    )
    .fetch_optional(db.read())
    .await?;
    let Some(row) = row else {
        return Ok(());
    };
    if let Some(title) = row.title {
        album.title = title;
    }
    album.artist_id = row.artist_id;
    album.artist = row.artist;
    album.year = row.year;
    album.release_date = row.release_date;
    album.label = row.label;
    album.genres = sqlx::query_as!(
        AlbumGenre,
        r#"SELECT DISTINCT g.id AS "id!", g.name AS "name!",
                  g.id IS json_extract(a.file_values, '$.genre_primary_id') AS "primary!: bool"
           FROM albums AS a
           JOIN tracks AS t ON t.album_id = a.id AND t.missing_since IS NULL
           JOIN track_genres AS tg ON tg.track_id = t.id
           JOIN genres AS g ON g.id = tg.genre_id
           WHERE a.id = ?
           ORDER BY 3 DESC, g.name"#,
        album.id
    )
    .fetch_all(db.read())
    .await?;
    Ok(())
}

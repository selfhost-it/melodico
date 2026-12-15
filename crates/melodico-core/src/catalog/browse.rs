//! The ids that the apps browse: the main artists, the albums of an artist, the songs of an album.

use crate::db::Db;
use crate::library::Error;

/// The main artists of at least one album: those of the indexes. Guests are not.
pub async fn main_artist_ids(db: &Db) -> Result<Vec<i64>, Error> {
    Ok(
        sqlx::query_scalar("SELECT id FROM artists WHERE album_count > 0 ORDER BY id")
            .fetch_all(db.read())
            .await?,
    )
}

/// The albums of which `artist` is the main artist, the oldest first.
pub async fn artist_album_ids(db: &Db, artist: i64) -> Result<Vec<i64>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM albums WHERE album_artist_id = ? AND track_count > 0
         ORDER BY coalesce(year, 0), sort_title, id",
    )
    .bind(artist)
    .fetch_all(db.read())
    .await?)
}

/// The present songs of `album`, by disc and number.
pub async fn album_song_ids(db: &Db, album: i64) -> Result<Vec<i64>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM tracks WHERE album_id = ? AND missing_since IS NULL
         ORDER BY coalesce(disc_no, 1), track_no IS NULL, track_no, sort_title, id",
    )
    .bind(album)
    .fetch_all(db.read())
    .await?)
}

/// When the library last changed, in Unix milliseconds: the latest album written, artist created
/// or scan ended. The end of a scan counts because a scan can take an album or an artist out of the
/// indexes without writing it: its last track goes missing, or a purge deletes it.
pub async fn last_modified(db: &Db) -> Result<i64, Error> {
    let seconds: i64 = sqlx::query_scalar(
        "SELECT max(coalesce((SELECT max(updated_at) FROM albums), 0),
                    coalesce((SELECT max(created_at) FROM artists), 0),
                    coalesce((SELECT max(finished_at) FROM jobs WHERE kind = 'scan'), 0))",
    )
    .fetch_one(db.read())
    .await?;
    Ok(seconds * 1000)
}

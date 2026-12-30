//! What a scan brings up to date after its writes, in the same transaction: the albums,
//! artists and genres the writes touched, and the artists and genres left without references.

mod album;
mod artist;
mod genre;

use std::collections::BTreeSet;

use sqlx::SqliteConnection;

use crate::links::Ids;

/// The rows whose derived values a write may have changed.
#[derive(Debug, Default)]
pub struct Touched {
    pub albums: BTreeSet<i64>,
    pub artists: BTreeSet<i64>,
    pub genres: BTreeSet<i64>,
}

/// Adds the albums, artists and genres of the tracks `ids` to `touched`.
pub async fn touch_tracks(
    db: &mut SqliteConnection,
    ids: &[i64],
    touched: &mut Touched,
) -> sqlx::Result<()> {
    for id in ids {
        let album = sqlx::query_scalar!("SELECT album_id FROM tracks WHERE id = ?", id)
            .fetch_one(&mut *db)
            .await?;
        touched.albums.insert(album);
        let artists =
            sqlx::query_scalar!("SELECT artist_id FROM track_artists WHERE track_id = ?", id)
                .fetch_all(&mut *db)
                .await?;
        touched.artists.extend(artists);
        let genres =
            sqlx::query_scalar!("SELECT genre_id FROM track_genres WHERE track_id = ?", id)
                .fetch_all(&mut *db)
                .await?;
        touched.genres.extend(genres);
    }
    Ok(())
}

/// Brings up to date the rows in `touched`, deletes those left orphan, and empties it.
pub async fn refresh(
    db: &mut SqliteConnection,
    touched: &mut Touched,
    artists: &mut Ids,
    genres: &mut Ids,
) -> sqlx::Result<()> {
    let albums = std::mem::take(&mut touched.albums);
    for &id in &albums {
        album::refresh(db, id, artists, touched).await?;
    }
    crate::artists::identity::tagged(db, &albums, &mut touched.artists).await?;
    let ids = std::mem::take(&mut touched.artists);
    for id in &ids {
        artist::refresh(db, *id).await?;
    }
    artists.forget(&artist::delete_orphans(db, Some(&ids)).await?);
    let ids = std::mem::take(&mut touched.genres);
    for id in &ids {
        genre::refresh(db, *id).await?;
    }
    genres.forget(&genre::delete_orphans(db, Some(&ids)).await?);
    Ok(())
}

/// Deletes every artist and genre without references, such as those of the tracks a purge
/// deleted.
pub async fn sweep(
    db: &mut SqliteConnection,
    artists: &mut Ids,
    genres: &mut Ids,
) -> sqlx::Result<()> {
    artists.forget(&artist::delete_orphans(db, None).await?);
    genres.forget(&genre::delete_orphans(db, None).await?);
    Ok(())
}

/// `ids` as a JSON array, for `json_each`; `None` for every row.
fn json_ids(ids: Option<&BTreeSet<i64>>) -> Option<String> {
    ids.map(|ids| serde_json::json!(ids).to_string())
}

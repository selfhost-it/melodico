//! Local artist pictures are independent of album artwork and JSON publication.
mod scan;
mod write;
pub(crate) use scan::{reconcile, scan};
pub(crate) use write::{propagate_shared, publish_shared};

use crate::covers;
use melodico_core::{
    db::Db,
    settings::storage::{Category, Destination},
};
use sqlx::SqliteConnection;
use std::{io, path::Path};

pub fn read(root: &Path, folder: &str) -> io::Result<Vec<u8>> {
    let path = Path::new(folder).join("artist.jpg");
    covers::read(Some(root), root, "folder", &path.to_string_lossy())
}

/// Look for a portable fallback only when the unavailable archived version is known.
pub async fn archive_hash(db: &Db, id: i64, image: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT photo_hash FROM artist_profiles WHERE artist_id=? AND photo_ref=? AND photo_hash IS NOT NULL")
        .bind(id).bind(image).fetch_optional(db.read()).await
}

/// Pin and recheck a local picture on a cache miss. An offline directory need
/// not prevent display if the same bytes are available in an older album copy.
pub async fn locations(db: &Db, id: i64, hash: &str) -> sqlx::Result<Vec<String>> {
    let central = sqlx::query_scalar::<_, String>(
        "SELECT s.uuid FROM shared_portraits s JOIN artist_profiles p USING(artist_id,uuid)
            WHERE s.artist_id=? AND s.hash=?",
    )
    .bind(id)
    .bind(hash)
    .fetch_optional(db.read())
    .await?;
    let mut folders = sqlx::query_scalar("SELECT f.path FROM artist_copies c
        JOIN albums a ON a.id=c.album_id AND c.artist_id=a.album_artist_id
        JOIN folders f ON a.folder_id=f.id WHERE c.artist_id=? AND c.photo_hash=? AND a.track_count>0")
        .bind(id).bind(hash).fetch_all(db.read()).await?;
    if let Some(uuid) = central {
        folders.insert(0, super::shared::folder(&uuid));
    }
    Ok(folders)
}

pub fn local(root: &Path, folders: &[String], hash: &str) -> io::Result<Vec<u8>> {
    folders
        .iter()
        .find_map(|folder| {
            read(root, folder)
                .ok()
                .filter(|bytes| covers::hash(bytes) == hash)
        })
        .ok_or(io::ErrorKind::NotFound.into())
}

/// The archive reference must still be the selected one. Album imports may
/// deliberately keep a different picture previously chosen by the owner.
pub async fn select(
    db: &mut SqliteConnection,
    id: i64,
    reference: i64,
    hash: &str,
    stamp: &str,
    _album: Option<i64>,
) -> sqlx::Result<()> {
    let Some(previous) = sqlx::query_scalar::<_, Option<String>>(
        "SELECT photo_hash FROM artist_profiles p JOIN artists a ON a.id=p.artist_id
        WHERE artist_id=? AND a.image_ref=?",
    )
    .bind(id)
    .bind(reference.to_string())
    .fetch_optional(&mut *db)
    .await?
    else {
        return Ok(());
    };
    let same = previous.as_deref() == Some(hash);
    sqlx::query(
        "UPDATE artist_profiles SET photo_ref=?,photo_hash=?,
            photo_updated=CASE WHEN ? AND photo_updated IS NOT NULL THEN photo_updated ELSE ? END WHERE artist_id=?",
    )
    .bind(reference.to_string())
    .bind(hash)
    .bind(same)
    .bind(stamp)
    .bind(id)
    .execute(&mut *db)
    .await?;
    queue(db, id, true).await
}

/// A new import can keep an earlier selection, including a local portrait.
/// A scan alone never requests publication.
pub(super) async fn available(db: &mut SqliteConnection, _album: i64, id: i64) -> sqlx::Result<()> {
    queue(db, id, false).await
}

async fn queue(db: &mut SqliteConnection, id: i64, selected: bool) -> sqlx::Result<()> {
    if Category::ArtistPhotos.read(db).await? != Destination::Album {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO shared_portraits(artist_id,uuid,pending)
         SELECT p.artist_id,p.uuid,1 FROM artist_profiles p JOIN artists r ON r.id=p.artist_id
         WHERE p.artist_id=?1 AND p.photo_ref=r.image_ref AND p.photo_hash IS NOT NULL
           AND EXISTS(SELECT 1 FROM albums WHERE album_artist_id=?1 AND track_count>0)
           AND (?2 OR NOT EXISTS(SELECT 1 FROM artist_copies WHERE artist_id=?1 AND photo_conflict))
         ON CONFLICT(artist_id) DO UPDATE SET pending=1, failure=NULL
           WHERE uuid=excluded.uuid AND (?2 OR (hash IS NULL AND NOT conflict))",
    )
    .bind(id)
    .bind(selected)
    .execute(db)
    .await?;
    Ok(())
}

/// Album imports hold the album guard. The portrait uses an independent artist guard.
pub async fn flush(db: &Db, root: &Path, album: i64, data: &Path) -> sqlx::Result<bool> {
    let artist = super::main_artist(db.read().acquire().await?.as_mut(), album).await?;
    if artist.is_some() {
        propagate_shared(db, root, data, artist, &|| false).await?;
    }
    // A shared portrait never needs an album document update.
    Ok(false)
}

//! Local artist pictures are independent of album artwork and JSON publication.
mod scan;
pub(crate) use scan::{reconcile, scan};

use crate::{covers, portable, publish, sync};
use melodico_core::{
    db::Db,
    settings::storage::{Category, Destination},
};
use serde_json::json;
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
/// not prevent display if the same bytes are available in another album.
pub async fn locations(db: &Db, id: i64, hash: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT f.path FROM artist_copies c
        JOIN albums a ON a.id=c.album_id AND c.artist_id=a.album_artist_id
        JOIN folders f ON a.folder_id=f.id WHERE c.artist_id=? AND c.photo_hash=? AND a.track_count>0")
        .bind(id).bind(hash).fetch_all(db.read()).await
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
    album: Option<i64>,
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
    if Category::MusicCovers.read(db).await? == Destination::Album {
        sqlx::query(
            "INSERT INTO artist_updates(album_id,artist_id,portrait)
          SELECT id,album_artist_id,1 FROM albums WHERE album_artist_id=?1 AND track_count>0
                AND (?2 IS NULL OR id=?2)
          ON CONFLICT(album_id) DO UPDATE SET artist_id=excluded.artist_id,portrait=1,
            failure=NULL,conflict=0",
        )
        .bind(id)
        .bind(album.filter(|_| same))
        .execute(db)
        .await?;
    }
    Ok(())
}

/// An album import can keep a previously chosen or recovered picture.
/// Only queue missing copies. The scan itself never publishes a picture.
pub(super) async fn available(db: &mut SqliteConnection, album: i64, id: i64) -> sqlx::Result<()> {
    if Category::MusicCovers.read(db).await? == Destination::Album {
        sqlx::query(
            "INSERT INTO artist_updates(album_id,artist_id,portrait)
          SELECT ?1,p.artist_id,1 FROM artist_profiles p JOIN artists r ON r.id=p.artist_id
          WHERE p.artist_id=?2 AND p.photo_ref=r.image_ref AND p.photo_hash IS NOT NULL
            AND NOT EXISTS(SELECT 1 FROM artist_copies c WHERE c.artist_id=?2 AND
              (c.photo_conflict OR (c.album_id=?1 AND c.photo_hash IS NOT NULL)))
          ON CONFLICT(album_id) DO UPDATE SET artist_id=?2,portrait=1",
        )
        .bind(album)
        .bind(id)
        .execute(db)
        .await?;
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Choice {
    artist: i64,
    hash: String,
    stamp: Option<String>,
    path: String,
    reference: String,
    managed: Option<String>,
    blocked: bool,
    prior_conflict: bool,
    deferred: bool,
}

impl Choice {
    async fn load(db: &Db, album: i64) -> sqlx::Result<Option<Self>> {
        sqlx::query_as::<_, Self>(
        "SELECT p.artist_id AS artist,p.photo_hash AS hash,p.photo_updated AS stamp,
            f.path,p.photo_ref AS reference,coalesce(c.managed,x.managed) AS managed,u.conflict AS prior_conflict,
            json_extract(d.state,'$.issue') IS 'edition' AS blocked,
            (coalesce(json_array_length(d.state,'$.conflicts'),0)>0 OR
              coalesce(json_extract(d.state,'$.issue'),'') NOT IN ('','edition')) AS deferred
        FROM artist_updates u JOIN albums a ON u.album_id=a.id AND u.artist_id=a.album_artist_id
        JOIN artists r ON r.id=a.album_artist_id JOIN folders f ON f.id=a.folder_id
        JOIN artist_profiles p ON p.artist_id=u.artist_id AND p.photo_ref=r.image_ref
        LEFT JOIN artist_copies c ON c.album_id=a.id AND c.artist_id=p.artist_id
        LEFT JOIN previous_portraits x ON x.album_id=a.id
        LEFT JOIN album_documents d ON d.album_id=a.id
        WHERE u.album_id=? AND u.portrait AND a.track_count>0",
    )
    .bind(album)
    .fetch_optional(db.read())
    .await
    }

    fn publish(&self, root: &Path, data: &Path, sources: &[String]) -> io::Result<bool> {
        if self.blocked {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let folder = Path::new(&self.path);
        let dir = portable::directory(root, folder)?;
        let current = publish::existing(&dir, "artist.jpg", covers::MAX_BYTES)?;
        if current.as_ref() == Some(&self.hash) {
            return Ok(false);
        }
        if self.prior_conflict || current != self.managed {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let bytes = if self.reference.starts_with("local-") {
            local(root, sources, &self.hash)?
        } else if self.reference.bytes().all(|b| b.is_ascii_digit()) {
            covers::read(
                Some(data),
                data,
                "folder",
                &format!("deezer/artists/{}.jpg", self.reference),
            )?
        } else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        if covers::hash(&bytes) != self.hash {
            return Err(io::ErrorKind::InvalidData.into());
        }
        publish::write(
            root,
            folder,
            publish::Target::Portrait,
            &bytes,
            self.managed.as_deref(),
        )?;
        Ok(true)
    }

    async fn reference(&self, db: &mut SqliteConnection, album: i64) -> sqlx::Result<bool> {
        if Category::MusicMetadata.read(db).await? != Destination::Album {
            return Ok(false);
        }
        let mut state = portable::current(db, album).await?;
        if state.keep_database || state.issue.is_some() || !state.conflicts.is_empty() {
            return Ok(false);
        }
        let mut next = json!({"path":"artist.jpg","sha256":self.hash});
        if let Some(date) = &self.stamp {
            next["updatedAt"] = json!(date);
        }
        if state.visible["artist"]["photo"] == next {
            return Ok(false);
        }
        if !state.pending {
            state.references.standalone = true;
            state.patch = if state.file.is_null() {
                portable::Patch::Full
            } else {
                portable::Patch::Artist
            };
        }
        if state.visible["artist"].is_null() {
            super::include(db, album, &mut state).await?;
        }
        state
            .references
            .remember_photo(&state.visible["artist"]["photo"]);
        if let Some(fields) = state.visible.as_object_mut() {
            fields.remove("unassignedArtistPhoto");
        }
        state.visible["artist"]["photo"] = next;
        state.pending = true;
        state.repair_version = None;
        portable::save(db, album, &state).await?;
        Ok(true)
    }
}

/// A portrait can arrive before the first document scan for a new credit.
/// Keep the album's observed profile only if it belongs to that same artist.
pub(crate) async fn record(
    db: &mut SqliteConnection,
    album: i64,
    artist: i64,
    hash: &str,
    date: Option<&str>,
    managed: bool,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO artist_copies(album_id,artist_id,photo_hash,photo_updated,managed)
         VALUES(?1,?2,?3,?4,?5) ON CONFLICT(album_id) DO UPDATE SET
           profile=iif(artist_id=?2,profile,NULL),profile_conflict=iif(artist_id=?2,profile_conflict,0),
           declared_date=iif(artist_id=?2,declared_date,NULL),
           artist_id=?2,photo_hash=?3,photo_updated=?4,managed=?5,stamp=NULL,photo_conflict=0",
    )
    .bind(album)
    .bind(artist)
    .bind(hash)
    .bind(date)
    .bind(managed.then_some(hash))
    .execute(&mut *db)
    .await?;
    sqlx::query("DELETE FROM previous_portraits WHERE album_id=?")
        .bind(album)
        .execute(db)
        .await?;
    Ok(())
}

/// Caller holds the album guard. Do not infer ownership of matching bytes.
pub async fn flush(db: &Db, root: &Path, album: i64, data: &Path) -> sqlx::Result<bool> {
    let choice = Choice::load(db, album).await?;
    let Some(choice) = choice else {
        return Ok(false);
    };
    // Keep the original queued version until an album conflict is resolved.
    // Publishing just the JPEG here could leave its old hash in the document.
    if choice.deferred
        && Category::MusicMetadata
            .read(db.read().acquire().await?.as_mut())
            .await?
            == Destination::Album
    {
        return Ok(false);
    }
    let sources = if choice.reference.starts_with("local-") {
        locations(db, choice.artist, &choice.hash).await?
    } else {
        Vec::new()
    };
    let Some(permit) = Category::MusicCovers.album_permit(db).await? else {
        return Ok(false);
    };
    let (root, data) = (root.to_owned(), data.to_owned());
    let (choice, result) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let result = choice.publish(&root, &data, &sources);
        (choice, result)
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    let mut tx = db.begin_write().await?;
    let current = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM artist_updates u JOIN artist_profiles p USING(artist_id)
          WHERE u.album_id=? AND u.artist_id=? AND u.portrait AND p.photo_hash=?)",
    )
    .bind(album)
    .bind(choice.artist)
    .bind(&choice.hash)
    .fetch_one(&mut *tx)
    .await?;
    let mut queued = false;
    match result {
        Ok(written) => {
            let managed = written || choice.managed.as_ref() == Some(&choice.hash);
            record(
                &mut tx,
                album,
                choice.artist,
                &choice.hash,
                choice.stamp.as_deref(),
                managed,
            )
            .await?;
            if current {
                queued = choice.reference(&mut tx, album).await?;
                sqlx::query(
                    "UPDATE artist_updates SET portrait=0,conflict=0,failure=NULL WHERE album_id=?",
                )
                .bind(album)
                .execute(&mut *tx)
                .await?;
                sqlx::query("DELETE FROM artist_updates WHERE album_id=? AND NOT metadata")
                    .bind(album)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("DELETE FROM collection_failures WHERE album_id=? AND kind='portrait'")
                    .bind(album)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        Err(e) if current => {
            let conflict = choice.prior_conflict
                || e.kind() == io::ErrorKind::AlreadyExists
                || e.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error());
            sqlx::query("UPDATE artist_updates SET failure=?,conflict=? WHERE album_id=?")
                .bind(json!(sync::reason(&e)).to_string())
                .bind(conflict)
                .bind(album)
                .execute(&mut *tx)
                .await?;
        }
        Err(_) => {}
    }
    tx.commit().await?;
    Ok(queued)
}

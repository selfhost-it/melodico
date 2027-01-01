//! Shared artist files under the music root. No user-supplied path components.
mod files;
mod scan;
pub(crate) use files::{directories, ensure, event, folder, writable};
pub(crate) use scan::scan;

use crate::{portable::Document, sync};
use melodico_core::{collection, config::media::Reason, db::Db, settings::storage::Category};
use serde_json::json;
use std::{io, path::Path};
use tokio::sync::{Mutex, MutexGuard};

#[derive(Debug)]
pub(crate) enum ResultFile {
    Available(usize),
    Written,
    Matching,
    Conflict,
    Missing,
    Failed(Reason),
}

pub(crate) async fn revision(db: &Db, root: &Path, id: i64) -> sqlx::Result<String> {
    let uuid =
        sqlx::query_scalar::<_, String>("SELECT uuid FROM artist_profiles WHERE artist_id=?")
            .bind(id)
            .fetch_one(db.read())
            .await?;
    let root = root.to_owned();
    tokio::task::spawn_blocking(move || files::competing(&root, &uuid).unwrap_or_default())
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))
}

pub(crate) async fn lock(id: i64) -> MutexGuard<'static, ()> {
    static LOCKS: [Mutex<()>; 97] = [const { Mutex::const_new(()) }; 97];
    LOCKS[usize::try_from(id.rem_euclid(97)).unwrap_or_default()]
        .lock()
        .await
}

#[derive(sqlx::FromRow)]
struct Stored {
    hash: Option<String>,
    pending: bool,
    conflict: bool,
    disputed: bool,
}

async fn stored(db: &Db, id: i64) -> sqlx::Result<Stored> {
    sqlx::query_as("SELECT s.hash,coalesce(s.pending,0) pending,coalesce(s.conflict,0) conflict,
        EXISTS(SELECT 1 FROM artist_copies c JOIN albums a ON a.id=c.album_id
            AND a.album_artist_id=c.artist_id WHERE c.artist_id=p.artist_id AND c.profile_conflict AND a.track_count>0) disputed
        FROM artist_profiles p LEFT JOIN shared_profiles s ON s.artist_id=p.artist_id AND s.uuid=p.uuid
        WHERE p.artist_id=?").bind(id).fetch_one(db.read()).await
}

fn compare(
    root: &Path,
    uuid: &str,
    bytes: &[u8],
    stored: &Stored,
    preview: bool,
) -> io::Result<ResultFile> {
    let baseline = stored.hash.as_deref();
    match files::read(root, uuid)? {
        Document::Valid { hash, .. } if hash == crate::covers::hash(bytes) => {
            return Ok(ResultFile::Matching);
        }
        Document::Valid { hash, .. }
            if stored.pending && !stored.conflict && Some(hash.as_str()) == baseline => {}
        Document::Missing if baseline.is_none() && !stored.conflict => (),
        _ => return Ok(ResultFile::Conflict),
    }
    if preview {
        writable(root, uuid)?;
        return Ok(ResultFile::Available(bytes.len()));
    }
    ensure(root, uuid)?;
    crate::publish::write(
        root,
        Path::new(&folder(uuid)),
        crate::publish::Target::Artist,
        bytes,
        baseline,
    )?;
    Ok(ResultFile::Written)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Preview,
    Transfer,
    Pending,
}

pub(crate) async fn publish(
    db: &Db,
    root: &Path,
    id: i64,
    action: Action,
) -> sqlx::Result<ResultFile> {
    let preview = action == Action::Preview;
    let _guard = lock(id).await;
    let (artist, mut prior) = {
        let artist = super::get(db.read().acquire().await?.as_mut(), id).await?;
        (artist, stored(db, id).await?)
    };
    if action == Action::Pending && !prior.pending {
        return Ok(ResultFile::Missing);
    }
    // Historical copies are create-only, including every retry. They may
    // never turn a conflicting file into an authorized replacement.
    prior.pending &= action == Action::Pending;
    if prior.disputed {
        return Ok(ResultFile::Conflict);
    }
    let profile = artist.document();
    let Ok(bytes) = collection::encode_artist(&profile) else {
        return Ok(ResultFile::Conflict);
    };
    let hash = crate::covers::hash(&bytes);
    let path = root.to_path_buf();
    let uuid = artist.uuid.clone();
    let permit = if preview {
        None
    } else {
        let Some(p) = Category::ArtistMetadata.album_permit(db).await? else {
            return Ok(ResultFile::Missing);
        };
        Some(p)
    };
    let (outcome, observed) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let result = match compare(&path, &uuid, &bytes, &prior, preview) {
            Ok(result) => result,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => ResultFile::Conflict,
            Err(e) => ResultFile::Failed(sync::reason(&e)),
        };
        let observed = if matches!(result, ResultFile::Conflict) && !preview {
            files::competing(&path, &uuid)
        } else {
            None
        };
        (result, observed)
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    if preview
        || (action == Action::Transfer
            && !matches!(outcome, ResultFile::Written | ResultFile::Matching))
    {
        return Ok(outcome);
    }
    let mut tx = db.begin_write().await?;
    let latest = super::get(&mut tx, id).await?;
    if latest.uuid == artist.uuid {
        let enabled = Category::ArtistMetadata.read(&mut tx).await?
            == melodico_core::settings::storage::Destination::Album;
        let failure = match outcome {
            ResultFile::Failed(reason) if enabled => Some(json!(reason).to_string()),
            _ => None,
        };
        let saved = matches!(outcome, ResultFile::Matching | ResultFile::Written);
        sqlx::query(
            "INSERT INTO shared_profiles(artist_id,uuid,hash,pending,conflict,failure,observed)
                VALUES (?,?,?,?,?,?,?) ON CONFLICT(artist_id) DO UPDATE SET uuid=excluded.uuid,
                hash=coalesce(excluded.hash,iif(uuid=excluded.uuid,hash,NULL)),
                stamp=NULL,observed=excluded.observed,pending=excluded.pending,conflict=excluded.conflict,failure=excluded.failure",
        )
        .bind(id)
        .bind(&artist.uuid)
        .bind(saved.then_some(hash))
        .bind(enabled && (!saved || latest.document() != profile))
        .bind(matches!(outcome, ResultFile::Conflict))
        .bind(failure).bind(observed)
        .execute(&mut *tx)
        .await?;
        if saved {
            sqlx::query("UPDATE artist_profiles SET bound=1 WHERE artist_id=? AND NOT bound")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(outcome)
}

// Background retries have no transfer item to verify. Re-check a complete
// representative album before touching a possibly remounted music root.
pub(super) async fn mounted(db: &Db, root: &Path, id: i64) -> sqlx::Result<bool> {
    let files = sqlx::query_as(
        "SELECT path,fingerprint FROM tracks WHERE missing_since IS NULL AND album_id=(
           SELECT min(id) FROM albums WHERE album_artist_id=? AND track_count>0)",
    )
    .bind(id)
    .fetch_all(db.read())
    .await?;
    let root = root.to_owned();
    tokio::task::spawn_blocking(move || crate::transfer::verify(&root, files).is_ok())
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))
}

pub(super) async fn propagate(
    db: &Db,
    root: &Path,
    artist: Option<i64>,
    cancelled: &impl Fn() -> bool,
) -> sqlx::Result<()> {
    let ids=sqlx::query_scalar("SELECT s.artist_id FROM shared_profiles s JOIN artist_profiles p
        ON p.artist_id=s.artist_id AND p.uuid=s.uuid WHERE s.pending AND NOT s.conflict AND (?1 IS NULL OR s.artist_id=?1)")
        .bind(artist).fetch_all(db.read()).await?;
    for id in ids {
        if cancelled() {
            break;
        }
        if mounted(db, root, id).await? {
            publish(db, root, id, Action::Pending).await?;
        }
    }
    Ok(())
}

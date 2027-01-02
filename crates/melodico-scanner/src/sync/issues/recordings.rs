//! A choice is about two exact recordings. Verify the saved and live views,
//! including the storage destination, before accepting any part of a request.
mod comparison;
use super::SyncIssue;
use crate::{
    artists, covers, fingerprint, lyrics,
    portable::{self, State},
    sync,
};
use comparison::{RecordingRow, pairs, rows};
use melodico_core::{
    collection::FILE_NAME,
    db::Db,
    settings::storage::{Category, Destination},
};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use std::{
    collections::{HashMap, HashSet},
    os::unix::fs::MetadataExt,
    path::Path,
};

#[derive(Serialize, utoipa::ToSchema)]
pub struct RecordingReview {
    revision: String,
    destination: Destination,
    rows: Vec<RecordingRow>,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordingResolution {
    revision: String,
    /// Omit a track to leave it unresolved.
    decisions: Vec<RecordingDecision>,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct RecordingDecision {
    track_id: i64,
    same: bool,
}

pub(super) fn describe(item: &mut SyncIssue, state: &State) {
    let count = pairs(state).len();
    if count > 0 {
        item.tracks = Some(count);
        return;
    }
    let cause = if state.export_recordings.is_some() {
        "export_changed"
    } else if state.pending && state.visible["artist"]["id"] != state.file["artist"]["id"] {
        "artist_identity"
    } else {
        "unmatched_paths"
    };
    item.detail = Some(cause.into());
}

#[derive(PartialEq)]
struct Snapshot {
    mtimes: HashMap<i64, i64>,
    state: State,
    folder: String,
    destination: Destination,
}

async fn load(conn: &mut SqliteConnection, id: i64) -> sqlx::Result<Option<Snapshot>> {
    let Some(state) = portable::load(conn, id).await? else {
        return Ok(None);
    };
    if state.issue.as_deref() != Some("ambiguous")
        || (!state.keep_database && state.file.is_null() != state.observed_hash.is_none())
    {
        return Ok(None);
    }
    let folder = sqlx::query_scalar::<_,String>(
        "SELECT f.path FROM albums a JOIN folders f ON a.folder_id=f.id WHERE a.id=? AND a.track_count>0",
    ).bind(id).fetch_optional(&mut *conn).await?;
    let Some(folder) = folder else {
        return Ok(None);
    };
    let destination = Category::MusicMetadata.read(conn).await?;
    let mtimes = sqlx::query_as::<_, (i64, i64)>(
        "SELECT id, file_mtime FROM tracks WHERE album_id = ? AND missing_since IS NULL",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    Ok(Some(Snapshot {
        mtimes,
        state,
        folder,
        destination,
    }))
}

enum Check {
    Content,
    Stamps,
}

fn stamp(meta: &std::fs::Metadata) -> (u64, u64, i64, i64, i64, i64) {
    (
        meta.ino(),
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec(),
    )
}

impl Snapshot {
    // Use only scanner paths. A valid document may name files the scanner
    // never observed. Never open those paths or follow directory links.
    async fn revision(&self, root: &Path, id: i64, check: Check) -> sqlx::Result<Option<String>> {
        let root = root.to_owned();
        let folder = self.folder.clone();
        let tracks = self.state.tags["tracks"].clone();
        let live = self.state.ids.len() - self.state.missing.len();
        let expected = self.state.observed_hash.clone();
        let indexed = self.mtimes.clone();
        let ids = self.state.ids.clone();
        let stamp = tokio::task::spawn_blocking(move || {
            let path = Path::new(&folder);
            let dir = portable::directory(&root, path).ok()?;
            if live != indexed.len() {
                return None;
            }
            // Also notice another copy added to an album or disc directory
            // while the administrator was reviewing the original list.
            let mut stamps = vec![stamp(&dir.metadata().ok()?)];
            match lyrics::open_audio(&root, &path.join(FILE_NAME)) {
                Ok(doc) if expected.is_some() => stamps.push(stamp(&doc.metadata().ok()?)),
                Err(e) if expected.is_none() && e.kind() == std::io::ErrorKind::NotFound => (),
                _ => return None,
            }
            if matches!(check, Check::Content) {
                let actual = match portable::read(&dir) {
                    portable::Document::Valid { hash, .. } => Some(hash),
                    portable::Document::Missing => None,
                    _ => return None,
                };
                if actual != expected {
                    return None;
                }
            }
            let mut dirs = HashSet::new();
            for (i, track) in tracks.as_array()?.get(..live)?.iter().enumerate() {
                let name = Path::new(track["path"].as_str()?);
                if let Some(parent) = name.parent()
                    && !parent.as_os_str().is_empty()
                    && dirs.insert(parent)
                {
                    let disc = portable::directory(&root, &path.join(parent)).ok()?;
                    stamps.push(stamp(&disc.metadata().ok()?));
                }
                let file = lyrics::open_audio(&root, &path.join(name)).ok()?;
                let meta = file.metadata().ok()?;
                if meta.mtime() != *indexed.get(&ids[i])?
                    || (matches!(check, Check::Content)
                        && fingerprint::opened(file).ok()? != track["fingerprint"].as_str()?)
                {
                    return None;
                }
                stamps.push(stamp(&meta));
            }
            Some(stamps)
        })
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        let Some(stamp) = stamp else { return Ok(None) };
        let bytes = serde_json::to_vec(&(id, &self.folder, self.destination, &self.state, stamp))
            .map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
        Ok(Some(covers::hash(&bytes)))
    }
}

pub async fn review(db: &Db, root: &Path, id: i64) -> sqlx::Result<Option<RecordingReview>> {
    let _guard = sync::lock(id).await;
    let Some(snapshot) = load(&mut *db.read().acquire().await?, id).await? else {
        return Ok(None);
    };
    let pairs = pairs(&snapshot.state);
    if pairs.is_empty() {
        return Ok(None);
    }
    let Some(revision) = snapshot.revision(root, id, Check::Content).await? else {
        return Ok(None);
    };
    Ok(Some(RecordingReview {
        revision,
        destination: snapshot.destination,
        rows: rows(&snapshot.state, &pairs),
    }))
}

fn choose(s: &mut State, choices: &[RecordingDecision]) -> bool {
    let mut eligible: HashMap<_, _> = pairs(s)
        .into_iter()
        .map(|(i, j)| (s.ids[i], (i, j)))
        .collect();
    for choice in choices {
        let Some((i, j)) = eligible.remove(&choice.track_id) else {
            return false;
        };
        if choice.same {
            if !s.can_confirm_recording(i, j) {
                return false;
            }
            s.confirm_recording(i, j);
        } else {
            s.different_recording(i, j);
        }
    }
    true
}

pub async fn apply(
    db: &Db,
    root: &Path,
    id: i64,
    input: RecordingResolution,
) -> sqlx::Result<Option<bool>> {
    if input.decisions.is_empty() {
        return Ok(None);
    }
    let _guard = sync::lock(id).await;
    let Some(snapshot) = load(&mut *db.read().acquire().await?, id).await? else {
        return Ok(None);
    };
    if snapshot.revision(root, id, Check::Content).await?.as_ref() != Some(&input.revision) {
        return Ok(None);
    }
    let _settings = db.transfer_gate.lock().await;
    let mut tx = db.begin_write().await?;
    let Some(latest) = load(&mut tx, id).await? else {
        return Ok(None);
    };
    // The writer and settings gate can both be busy after the content check.
    // Reopen every path after those waits. Compare file identity, length and
    // nanosecond stamps without reading audio content with the writer held.
    if snapshot != latest
        || latest.revision(root, id, Check::Stamps).await?.as_ref() != Some(&input.revision)
    {
        return Ok(None);
    }
    let mut old = snapshot.state;
    let current = portable::catalog(&mut tx, id).await?;
    if current.ids != old.ids
        || current.missing != old.missing
        || current.tags["tracks"] != old.tags["tracks"]
        || current.track_albums != old.track_albums
        || current.track_releases != old.track_releases
        || !choose(&mut old, &input.decisions)
    {
        return Ok(None);
    }
    let doc = match old.observed_hash.clone() {
        Some(hash) => portable::Document::Valid {
            value: old.file.clone(),
            hash,
        },
        None => portable::Document::Missing,
    };
    let mut next = portable::reconcile(Some(&old), current, doc, &HashMap::new());
    artists::recover::protect(&mut tx, id, Some(&old), &mut next).await?;
    // Only a completely reviewed album may be published. Never acknowledge
    // concurrent field edits or a change to the original pending document.
    if next.issue.is_none() && next.pending && next.observed_hash != next.baseline_hash {
        next.issue = Some("changed".into());
    }
    let publish = next.issue.is_none()
        && !next.keep_database
        && !next.file.is_null()
        && next.conflicts.is_empty()
        && snapshot.destination == Destination::Album;
    if publish {
        next.pending = true;
        next.patch = portable::Patch::Full;
        next.references.standalone = false;
        next.repair_version = None;
    }
    portable::project(&mut tx, id, &next).await?;
    portable::save(&mut tx, id, &next).await?;
    tx.commit().await?;
    if publish {
        sync::flush(db, root, id).await?;
        // A concurrent edit or an encoding failure leaves the document pending
        // without an I/O failure. Check the persisted result under the album lock.
        let pending: bool = sqlx::query_scalar(
            "SELECT json_extract(state,'$.pending') FROM album_documents WHERE album_id = ?",
        )
        .bind(id)
        .fetch_one(db.read())
        .await?;
        return Ok(Some(!pending));
    }
    Ok(Some(true))
}

#[cfg(test)]
mod tests;

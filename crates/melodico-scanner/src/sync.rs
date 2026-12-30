//! Keep album edits durable before attempting a write on a possibly disconnected volume.
//! A writer holds the album guard from the first read until it records the outcome.
pub mod issues;
pub mod recovery;
pub mod upgrade;
use std::{
    io,
    path::{Path, PathBuf},
};

use melodico_core::{
    collection,
    config::media::Reason,
    db::Db,
    settings::storage::{Category, Destination},
};
use serde_json::{Value, json};
use sqlx::SqliteConnection;
use tokio::{
    sync::{Mutex, MutexGuard},
    task::spawn_blocking,
};

use crate::{
    covers,
    portable::{self, State},
    publish::{self, Target},
};

/// Bound the number of locks independently of the size of the library.
pub async fn lock(album: i64) -> MutexGuard<'static, ()> {
    static LOCKS: [Mutex<()>; 97] = [const { Mutex::const_new(()) }; 97];
    LOCKS[usize::try_from(album.rem_euclid(97)).unwrap_or_default()]
        .lock()
        .await
}

pub async fn folder(db: &Db, album: i64) -> sqlx::Result<PathBuf> {
    sqlx::query_scalar::<_, String>(
        "SELECT f.path FROM albums a JOIN folders f ON a.folder_id=f.id WHERE a.id=?",
    )
    .bind(album)
    .fetch_one(db.read())
    .await
    .map(PathBuf::from)
}

fn replace(item: &mut Value, key: &str, value: &Value) {
    if value.is_null() {
        if let Some(fields) = item.as_object_mut() {
            fields.remove(key);
        }
    } else {
        item[key] = value.clone();
    }
}

// Remove only fields that still belong to the previous import. After reimport,
// fallback contains only the newly accepted fields, never an old raw provider response.
fn edit(
    shown: &mut Value,
    local: &mut Value,
    tags: &Value,
    accepted: &Value,
    stamp: &str,
    fill: bool,
) {
    let before = shown.clone();
    if let Some(fields) = before.as_object() {
        for (key, field) in fields {
            if field["source"] == "deezer" {
                replace(shown, key, &tags[key]);
                local[key] = tags[key].clone();
            }
        }
    }
    if let Some(fields) = accepted.as_object() {
        for (key, field) in fields {
            // Imports already test the raw tag, which may be absent even
            // when the catalog shows a generated title from the filename.
            if key != "deezerId"
                && shown[key]["source"] == "manual"
                && (fill || shown[key]["value"] == field["value"])
            {
                continue;
            }
            shown[key] = field.clone();
            local[key] = field.clone();
        }
    }
    if *shown != before {
        shown["updatedAt"] = json!(stamp);
    }
}

/// Call after applying or clearing the import and before committing its transaction.
/// Only accepted fields survive in the new override columns.
pub async fn imported(
    db: &mut SqliteConnection,
    album: i64,
    mut state: State,
    stamp: &str,
    import: Option<&crate::imports::Import>,
) -> sqlx::Result<()> {
    let fill = import.is_some_and(|request| request.fill);
    let mut fresh = portable::catalog(db, album).await?;
    if fresh.ids != state.ids {
        return Err(sqlx::Error::Protocol(
            "track list changed during import".into(),
        ));
    }
    // A provider comparison cannot include temporarily unavailable recordings.
    // Keep their original sources and corrections until the scanner retires them.
    for (i, id) in state.ids.iter().enumerate() {
        // The legacy projection folds local guests into the displayed artist
        // list. Those guests did not come from the provider.
        if let Some(request) = import
            && !request
                .tracks
                .iter()
                .any(|t| t.track_id == *id && t.artists.len() > 1)
            && let Some(fields) = fresh.fallback["tracks"][i].as_object_mut()
        {
            fields.remove("guests");
        }
        if import.is_some() && state.missing.contains(id) {
            fresh.fallback["tracks"][i] = state.fallback["tracks"][i].clone();
        }
    }
    state.fallback = fresh.fallback;
    covers::portable::select(db, album, &mut state, stamp).await?;
    let credit = state.visible["album"]["artists"].clone();
    edit(
        &mut state.visible["album"],
        &mut state.local["album"],
        &state.tags["album"],
        &state.fallback["album"],
        stamp,
        fill,
    );
    for i in 0..state.ids.len() {
        if import.is_some() && state.missing.contains(&state.ids[i]) {
            continue;
        }
        edit(
            &mut state.visible["tracks"][i],
            &mut state.local["tracks"][i],
            &state.tags["tracks"][i],
            &state.fallback["tracks"][i],
            stamp,
            fill,
        );
    }
    state.repair_version = None;
    state.references.standalone = false;
    state.pending = Category::MusicMetadata.read(db).await? == Destination::Album;
    if state.pending && state.keep_database {
        // Keep the accepted snapshot for retries. Only a successful publication
        // ends the prior decision to keep a removed document in the database.
        state.baseline_hash = None;
    }
    if !state.pending {
        state.failure = None;
    }
    crate::artists::identity::retain_credit(&mut state, &credit);
    portable::project(db, album, &state).await?;
    crate::artists::imported(db, album, &mut state, stamp, import).await?;
    portable::save(db, album, &state).await
}

pub fn published(state: &mut State, hash: String) {
    state.references = melodico_core::settings::References::default();
    state.observed_hash = Some(hash.clone());
    state.baseline_hash = Some(hash);
    if state.patch == portable::Patch::Artist {
        state.file["artist"] = state.visible["artist"].clone();
        replace(
            &mut state.file,
            "unassignedArtistPhoto",
            &state.visible["unassignedArtistPhoto"],
        );
        state.file["schemaVersion"] = collection::ALBUM_VERSION.into();
        state.patch = crate::portable::Patch::Full;
    } else {
        state.file = state.visible.clone();
        if let Some(version) = state.repair_version.take() {
            state.file["schemaVersion"] = version.into();
        }
        state.bindings = (0..state.ids.len()).map(Some).collect();
        state.local = json!({"album":{},"tracks":vec![json!({}); state.ids.len()]});
    }
    state.pending = false;
    state.export_recordings = None;
    state.keep_database = false;
    state.changed = false;
    state.failure = None;
    state.issue = None;
    state.detail = None;
}

/// Idempotent after a crash between rename and SQLite commit. Only the exact
/// expected bytes count as already published, never a successful permission test.
fn write(root: &Path, path: &Path, bytes: &[u8], expected: Option<&str>) -> io::Result<String> {
    let hash = covers::hash(bytes);
    if let Ok(dir) = portable::directory(root, path)
        && matches!(portable::read(&dir),portable::Document::Valid{hash:current,..} if current==hash)
    {
        return Ok(hash);
    }
    publish::write(root, path, Target::Metadata, bytes, expected)
}

pub fn reason(error: &io::Error) -> Reason {
    error.raw_os_error().map_or(Reason::Io, |n| {
        Reason::from(rustix::io::Errno::from_raw_os_error(n))
    })
}

fn encode(state: &State) -> Result<Vec<u8>, collection::Error> {
    if state.patch == portable::Patch::Artist {
        let mut file = state.file.clone();
        file["schemaVersion"] = collection::ALBUM_VERSION.into();
        file["artist"] = state.visible["artist"].clone();
        replace(
            &mut file,
            "unassignedArtistPhoto",
            &state.visible["unassignedArtistPhoto"],
        );
        return collection::encode_album(&file);
    }
    if let Some(version) = state.repair_version {
        let mut original = state.visible.clone();
        original["schemaVersion"] = version.into();
        collection::encode_same_version(&original)
    } else {
        collection::encode_album(&state.visible)
    }
}

/// The caller holds the album guard. No database connection is held across file I/O.
pub async fn flush(db: &Db, root: &Path, album: i64) -> sqlx::Result<Option<Reason>> {
    // A settings change can also retract queued cover and lyric references.
    // Read the entire publication under the same permit as the actual write.
    let Some(permit) = Category::MusicMetadata.album_permit(db).await? else {
        return Ok(None);
    };
    let Some(mut state) = portable::load(db.read().acquire().await?.as_mut(), album).await? else {
        return Ok(None);
    };
    if !state.pending || !state.conflicts.is_empty() || state.issue.is_some() {
        return Ok(None);
    }
    let path = folder(db, album).await?;
    let recordings = state.export_recordings.clone();
    if let Some(expected) = &recordings {
        let indexed=sqlx::query_as::<_,(String,String)>("SELECT path,fingerprint FROM tracks WHERE album_id=? AND missing_since IS NULL ORDER BY path")
            .bind(album).fetch_all(db.read()).await?;
        if expected != &indexed {
            state.issue = Some("ambiguous".into());
            state.failure = None;
            portable::save(db.write().acquire().await?.as_mut(), album, &state).await?;
            return Ok(None);
        }
    }
    match encode(&state) {
        Ok(bytes) => {
            let expected = state.baseline_hash.clone();
            let root = root.to_path_buf();
            let result = spawn_blocking(move || {
                let _permit = permit;
                if let Some(files) = recordings {
                    crate::transfer::verify(&root, files).map_err(|e| (e, "ambiguous"))?;
                }
                write(&root, &path, &bytes, expected.as_deref()).map_err(|e| (e, "changed"))
            })
            .await
            .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
            match result {
                Ok(hash) => published(&mut state, hash),
                Err((e, issue)) if e.kind() == io::ErrorKind::AlreadyExists => {
                    state.issue = Some(issue.into());
                    state.failure = None;
                }
                Err((e, _)) => state.failure = Some(reason(&e)),
            }
        }
        Err(e) => {
            state.issue = Some("invalid".into());
            state.detail = Some(e.to_string());
        }
    }
    portable::save(db.write().acquire().await?.as_mut(), album, &state).await?;
    Ok(state.failure)
}

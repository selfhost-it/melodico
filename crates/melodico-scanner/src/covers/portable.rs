//! An imported cover is usable from the archive immediately. Only an explicit choice
//! can queue its publication. A scan, even of identical bytes, never grants ownership.

use std::{io, path::Path};

use melodico_core::{
    config::media::Reason,
    db::Db,
    settings::storage::{Category, Destination},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{portable, publish, sync};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Publication {
    /// Hash of the last file published by this server, never inferred from the folder.
    managed: Option<String>,
    /// Portable reference preceding our first publication, for selective undo.
    previous: Value,
    /// Undo must not revert a later manual edit of the reference.
    written: Value,
    choice: Option<Choice>,
    pub pending: bool,
    pub conflict: bool,
    pub failure: Option<Reason>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Choice {
    reference: String,
    hash: String,
    updated_at: String,
}

/// Record the choice in the same transaction as the import, restore or requested
/// export of an existing import. Repeating the choice keeps its component date.
pub async fn select(
    db: &mut SqliteConnection,
    album: i64,
    state: &mut portable::State,
    stamp: &str,
) -> sqlx::Result<()> {
    let selected = sqlx::query_as::<_, (String, String)>(
        "SELECT json_extract(override_values, '$.cover_ref'),
                json_extract(override_values, '$.cover_hash')
           FROM albums WHERE id = ? AND json_extract(override_values, '$.cover_source') = 'deezer'",
    )
    .bind(album)
    .fetch_optional(&mut *db)
    .await?;
    let publication = &mut state.cover;
    let choice = selected.map(|(reference, hash)| Choice {
        updated_at: publication
            .choice
            .as_ref()
            .filter(|old| old.hash == hash)
            .map_or_else(|| stamp.to_owned(), |old| old.updated_at.clone()),
        reference,
        hash,
    });
    let undo =
        publication.managed.is_some() && (publication.choice.is_some() || publication.pending);
    publication.pending =
        (choice.is_some() || undo) && Category::MusicCovers.read(db).await? == Destination::Album;
    publication.choice = choice;
    publication.conflict = false;
    publication.failure = None;
    Ok(())
}

/// Remember only a new file we created, never a pre-existing identical JPEG.
pub(crate) async fn exported(
    db: &mut SqliteConnection,
    album: i64,
    hash: &str,
) -> sqlx::Result<()> {
    let mut state = portable::current(db, album).await?;
    let stamp: String = sqlx::query_scalar(
        "SELECT strftime('%Y-%m-%dT%H:%M:%SZ',updated_at,'unixepoch') FROM albums WHERE id=?",
    )
    .bind(album)
    .fetch_one(&mut *db)
    .await?;
    select(db, album, &mut state, &stamp).await?;
    state.cover.managed = Some(hash.into());
    state.cover.pending = false;
    portable::save(db, album, &state).await
}

impl Publication {
    pub(crate) fn link_export(&mut self, previous: &Value, reference: &Value) {
        if self.managed.is_some() {
            self.previous = previous.clone();
            self.written = reference.clone();
        }
    }
}

pub async fn pending(db: &Db) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT album_id FROM album_documents WHERE json_extract(state,'$.cover.pending')
           AND NOT json_extract(state,'$.cover.conflict')",
    )
    .fetch_all(db.read())
    .await
}

pub(crate) fn check_reference(folder: &std::fs::File) -> io::Result<()> {
    check_document_reference(portable::read(folder))
}

pub(crate) fn check_document_reference(doc: portable::Document) -> io::Result<()> {
    match doc {
        portable::Document::Valid { value, .. }
            if value["cover"]["path"]
                .as_str()
                .is_some_and(|p| p != "cover.jpg") =>
        {
            Err(io::ErrorKind::AlreadyExists.into())
        }
        portable::Document::Unreadable => Err(io::ErrorKind::Other.into()),
        _ => Ok(()),
    }
}

fn publish_cover(
    root: &Path,
    path: &Path,
    archive: &Path,
    publication: &Publication,
    metadata: Destination,
) -> io::Result<()> {
    let expected = publication.managed.as_deref();
    if let Some(choice) = &publication.choice {
        // A receiving server gives an explicit reference priority over cover.jpg.
        // Recheck the disk on every attempt, including retries after a disconnect.
        if metadata == Destination::Data {
            let folder = portable::directory(root, path)?;
            check_reference(&folder)?;
        }
        let bytes = super::read(None, archive, "deezer", &choice.reference)?;
        // This is the exact JPEG already decoded during import.
        if super::hash(&bytes) != choice.hash {
            return Err(io::ErrorKind::InvalidData.into());
        }
        publish::write(root, path, publish::Target::Cover, &bytes, expected)?;
    } else if let Some(hash) = expected {
        publish::remove_cover(root, path, hash)?;
    }
    Ok(())
}

fn published(state: &mut portable::State, metadata: bool) {
    let publication = &mut state.cover;
    publication.pending = false;
    let reference = if let Some(choice) = &publication.choice {
        publication.managed = Some(choice.hash.clone());
        if publication.written != state.visible["cover"] {
            publication.previous = state.visible["cover"].clone();
        }
        json!({"path":"cover.jpg","updatedAt":choice.updated_at})
    } else {
        publication.managed = None;
        if publication.written.take() != state.visible["cover"] {
            return;
        }
        publication.previous.take()
    };
    // A cover alone never opts an album into metadata export.
    if metadata
        && (state.pending || (!state.file.is_null() && !state.keep_database))
        && state.visible["cover"] != reference
    {
        if !state.pending {
            state.references.standalone = true;
        }
        state.references.remember_cover(&state.visible["cover"]);
        if reference.is_null() {
            if let Some(obj) = state.visible.as_object_mut() {
                obj.remove("cover");
            }
        } else {
            if publication.choice.is_some() {
                publication.written = reference.clone();
            }
            state.visible["cover"] = reference;
        }
        state.patch = crate::portable::Patch::Full;
        state.pending = true;
    }
}

/// Call under the album lock, before the independent metadata flush. A permission
/// failure keeps the choice for retry. A changed target needs a new decision.
pub async fn flush(
    db: &Db,
    root: &Path,
    album: i64,
    data_dir: &Path,
) -> sqlx::Result<Option<Reason>> {
    let Some(mut state) = portable::load(db.read().acquire().await?.as_mut(), album).await? else {
        return Ok(None);
    };
    if !state.cover.pending || state.cover.conflict || state.issue.as_deref() == Some("edition") {
        return Ok(state.cover.failure);
    }
    let path = sync::folder(db, album).await?;
    let Some(permit) = Category::MusicCovers.album_permit(db).await? else {
        state.cover.pending = false;
        state.cover.failure = None;
        portable::save(db.write().acquire().await?.as_mut(), album, &state).await?;
        return Ok(None);
    };
    let first = if state.cover.choice.is_none() {
        sqlx::query_scalar::<_, String>(
            "SELECT path FROM tracks WHERE album_id = ? AND missing_since IS NULL
             ORDER BY disc_no, track_no, path LIMIT 1",
        )
        .bind(album)
        .fetch_optional(db.read())
        .await?
    } else {
        None
    };
    // The cover permit holds the storage settings read lock across publication.
    let metadata = Category::MusicMetadata
        .read(db.read().acquire().await?.as_mut())
        .await?;
    let folder = root.to_path_buf();
    let archive = data_dir.join("deezer");
    let publication = state.cover.clone();
    let current = state.visible["cover"].clone();
    let (result, fallback) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let result = publish_cover(&folder, &path, &archive, &publication, metadata);
        // A rescan may have indexed our copy as the folder image in the meantime.
        let fallback = first.and_then(|track| {
            let preferred = if publication.written == current {
                publication.previous["path"].as_str()
            } else {
                current["path"].as_str()
            };
            let (cover, unread) =
                super::choose_from(&folder, path.to_str()?, Some(&track), preferred, false);
            (!unread || cover != super::Cover::NONE).then_some(cover)
        });
        (result, fallback)
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    state.cover.failure = None;
    let mut tx = db.begin_write().await?;
    if let Some(cover) = fallback {
        super::update::save(&mut tx, album, &cover, false).await?;
    }
    match result {
        Ok(()) => {
            let metadata = Category::MusicMetadata.read(&mut tx).await? == Destination::Album;
            published(&mut state, metadata);
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => state.cover.conflict = true,
        Err(e) => state.cover.failure = Some(sync::reason(&e)),
    }
    portable::save(&mut tx, album, &state).await?;
    tx.commit().await?;
    Ok(state.cover.failure)
}

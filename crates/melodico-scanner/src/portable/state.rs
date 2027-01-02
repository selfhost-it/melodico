//! Private scan state. Only the visible document can go into the collection.

use melodico_core::settings::storage::{Category, Destination};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::SqliteConnection;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Patch {
    #[default]
    Full,
    Artist,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub cover: crate::covers::portable::Publication,
    #[serde(skip_serializing_if = "melodico_core::settings::References::is_empty")]
    pub references: melodico_core::settings::References,
    /// Last valid input, in its original schema and track order. Null before first import.
    pub file: Value,
    /// Full effective document, including the current file references.
    pub visible: Value,
    /// Internal edits newer than the file. Track order follows `visible`.
    pub local: Value,
    /// Original audio tags in portable form, for selective refresh and undo.
    pub tags: Value,
    /// Legacy database enrichments available when the document omits a field.
    pub fallback: Value,
    /// JSON pointers to conflicting fields of `visible`.
    pub conflicts: Vec<String>,
    /// Effective incoming values including manual provenance inferred at first observation.
    pub alternatives: std::collections::BTreeMap<String, Value>,
    /// missing, future, invalid, unreadable, edition or ambiguous.
    pub issue: Option<String>,
    pub detail: Option<String>,
    /// Explicit approval of one document and one set of indexed recordings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved_edition: Option<String>,
    /// SHA-256 over the exact bytes. Remains at the original version during a pending write.
    pub baseline_hash: Option<String>,
    /// Hash of the latest valid comparison, including external changes during a retry.
    pub observed_hash: Option<String>,
    /// Only the profile and its portrait change in a pre-existing, possibly partial file.
    pub patch: Patch,
    pub pending: bool,
    /// Pinned recording identities for a create-only historical export.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export_recordings: Option<Vec<(String, String)>>,
    /// Last failed publication, independent of temporary permission checks.
    pub failure: Option<melodico_core::config::media::Reason>,
    pub keep_database: bool,
    /// An audio edit or rename changed the effective document in this scan.
    pub changed: bool,
    /// A scan may repair tags and paths but cannot upgrade the document format.
    pub repair_version: Option<u64>,
    /// Stable local ids, parallel to `visible.tracks`. Never written to the file.
    pub ids: Vec<i64>,
    /// Matching index in `file.tracks`, parallel to `visible.tracks`.
    pub bindings: Vec<Option<usize>>,
    /// Earlier corrections are kept apart until the recording is identified.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) held: std::collections::BTreeMap<i64, super::protection::Prior>,
    /// An administrator rejected the exact pairing, leaving its data in the database.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) different: std::collections::BTreeMap<i64, super::protection::Different>,
    /// Corrections for earlier recordings that may return at the same path.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) archived: std::collections::BTreeMap<i64, Vec<super::protection::Prior>>,
    /// Original release id per recording, independent of the prevailing edition.
    pub track_releases: Vec<Option<String>>,
    /// Document fingerprints confirmed by audio samples across retags, keyed by local id.
    pub verified_originals: std::collections::BTreeMap<i64, String>,
    /// Unavailable recordings retained at the end of the document until actual cleanup.
    pub missing: std::collections::BTreeSet<i64>,
    /// Original album tag per recording, independent of the prevailing album title.
    pub track_albums: Vec<Option<String>>,
}

pub async fn load(db: &mut SqliteConnection, album: i64) -> sqlx::Result<Option<State>> {
    sqlx::query_scalar!(
        "SELECT state FROM album_documents WHERE album_id = ?",
        album
    )
    .fetch_optional(db)
    .await?
    .map(|s| serde_json::from_str(&s).map_err(|e| sqlx::Error::Decode(Box::new(e))))
    .transpose()
}

/// Use before an edit. A server with no portable state starts with its existing imports.
pub async fn current(db: &mut SqliteConnection, album: i64) -> sqlx::Result<State> {
    let mut state = match load(db, album).await? {
        Some(state) => state,
        None => super::catalog(db, album).await?,
    };
    // An internal album snapshot can predate an edit to the shared profile.
    // Rebuild every new document, keeping pending and disputed inputs pinned.
    if state.file.is_null() && !state.pending && !state.keep_database && state.issue.is_none() {
        crate::artists::include(db, album, &mut state).await?;
    }
    Ok(state)
}

/// Save in the transaction that updates the indexed values. A later scan must check the
/// actual file again, since this can also be called after writing a new document.
pub async fn save(db: &mut SqliteConnection, album: i64, state: &State) -> sqlx::Result<()> {
    store(db, album, state, None).await
}

pub(super) async fn store(
    db: &mut SqliteConnection,
    album: i64,
    state: &State,
    stamp: Option<&str>,
) -> sqlx::Result<()> {
    // NULL is reserved for an interrupted audio refresh. A write or failed read
    // needs a file check, but no second catalog projection if the values match.
    let stamp = stamp.unwrap_or("check");
    // A settings change can commit after the file operation releases its permit
    // but before we obtain the single SQLite writer. Never revive a retired retry.
    let mut state = std::borrow::Cow::Borrowed(state);
    if !state.pending && !state.references.is_empty() {
        state.to_mut().references = melodico_core::settings::References::default();
    }
    if state.pending && !state.references.is_empty() {
        let metadata = Category::MusicMetadata.read(db).await? == Destination::Data;
        let lyrics = metadata || Category::MusicLyrics.read(db).await? == Destination::Data;
        let covers = metadata || Category::MusicCovers.read(db).await? == Destination::Data;
        if lyrics || covers {
            let item = state.to_mut();
            if item
                .references
                .retire(&mut item.visible, &item.ids, lyrics, covers)
            {
                item.pending = false;
                item.failure = None;
            }
        }
    }
    if state.pending && Category::MusicMetadata.read(db).await? == Destination::Data {
        let data = state.to_mut();
        data.pending = false;
        data.failure = None;
        data.baseline_hash.clone_from(&data.observed_hash);
    }
    if state.cover.pending && Category::MusicCovers.read(db).await? == Destination::Data {
        let image = &mut state.to_mut().cover;
        image.pending = false;
        image.failure = None;
    }
    if !state.pending && state.export_recordings.is_some() {
        state.to_mut().export_recordings = None;
    }
    if let Some(uuid) = state.file["artist"]["id"].as_str() {
        sqlx::query("UPDATE artist_profiles SET bound=1 WHERE uuid=? AND NOT bound")
            .bind(uuid)
            .execute(&mut *db)
            .await?;
    }
    let encoded =
        serde_json::to_string(state.as_ref()).map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
    sqlx::query!(
        "INSERT INTO album_documents (album_id, state, stamp) VALUES (?, ?, ?)
         ON CONFLICT(album_id) DO UPDATE SET state = excluded.state, stamp = excluded.stamp
         WHERE state IS NOT excluded.state OR stamp IS NOT excluded.stamp",
        album,
        encoded,
        stamp
    )
    .execute(&mut *db)
    .await?;
    // Cover scans compare a small stamp for every album. Keep these two hints
    // beside it so they never have to parse every track's complete document.
    let path = state.visible["cover"]["path"].as_str();
    let blocked = (state.issue.as_deref() == Some("edition")).then_some(true);
    sqlx::query!(
        "UPDATE albums SET file_values = json_patch(file_values,
               json_object('cover_path', ?2, 'cover_blocked', ?3))
         WHERE id = ?1 AND (json_extract(file_values, '$.cover_path') IS NOT ?2
                         OR json_extract(file_values, '$.cover_blocked') IS NOT ?3)",
        album,
        path,
        blocked
    )
    .execute(db)
    .await?;
    Ok(())
}

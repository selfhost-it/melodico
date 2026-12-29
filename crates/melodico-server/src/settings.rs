//! `GET` and `PUT /api/admin/settings`: the settings an admin changes from the UI, kept in the
//! `settings` table; `melodico.toml` is never written. The scheduler, the backup, the scan
//! and Deezer read them where they use them, so a change applies without a restart; the file
//! watcher reads its own at start. See docs/settings.md.

mod store;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use melodico_core::ai::usage::Limits;
use melodico_core::db::Db;
use melodico_core::events::Audience;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::AppState;
use crate::auth::RequireAdmin;
use crate::error::ApiError;

/// Every setting of the UI, by section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    pub library: Library,
    pub backup: Backup,
    pub deezer: Deezer,
    pub openlibrary: OpenLibrary,
    pub lyrics: LyricsSettings,
    pub radio: Radio,
    /// The daily limits of the AI functions.
    pub ai: Limits,
}

/// The library: the nightly scan, the file watcher, the missing tracks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = LibrarySettings)]
pub(crate) struct Library {
    /// The time of the nightly scan, `HH:MM` in the server's local time.
    pub scan_time: String,
    /// The file watcher of the music folder; a change applies at the next start.
    pub watch: bool,
    /// The days a missing track is kept before it is deleted, from 0 to 3650.
    pub missing_days: u32,
}

/// The nightly snapshot of the database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = BackupSettings)]
pub(crate) struct Backup {
    /// `HH:MM` in the server's local time.
    pub time: String,
    /// The snapshots kept, from 1 to 365.
    pub keep: u32,
}

/// When Open Library is off, melodico makes no requests for book metadata or images from Open Library.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = OpenLibrarySettings)]
pub(crate) struct OpenLibrary {
    pub enabled: bool,
}

/// Deezer: while it is off, melodico calls no Deezer API.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = DeezerSettings)]
pub(crate) struct Deezer {
    pub enabled: bool,
}

/// LRCLIB retrieval is opt-in. Local lyrics remain available in every mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LyricsSettings {
    pub mode: LyricsMode,
    pub storage: LyricsStorage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LyricsMode {
    #[default]
    Off,
    OnDemand,
    Automatic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LyricsStorage {
    #[default]
    Data,
    Album,
    External,
}

const LYRICS: &str = "lyrics";

/// Missing or malformed settings cannot enable external requests or writing to the library.
pub(crate) async fn lyrics(db: &Db) -> Result<LyricsSettings, ApiError> {
    Ok(melodico_core::settings::value(db, LYRICS)
        .await
        .map_err(ApiError::internal)?
        .and_then(|value| serde_json::from_str(&value).ok())
        .unwrap_or_default())
}

/// The weekly update of the radio catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = RadioSettings)]
pub(crate) struct Radio {
    pub weekday: Day,
    /// `HH:MM` in the server's local time.
    pub time: String,
}

/// A day of the week.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

/// A change of the settings: each section given replaces its own, the others stay as they are.
#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = SettingsChange)]
pub(crate) struct Change {
    pub library: Option<Library>,
    pub backup: Option<Backup>,
    pub deezer: Option<Deezer>,
    pub openlibrary: Option<OpenLibrary>,
    pub lyrics: Option<LyricsSettings>,
    pub radio: Option<Radio>,
    pub ai: Option<Limits>,
}

/// `GET /api/admin/settings`: every setting, the defaults for those never set.
#[utoipa::path(
    get,
    path = "/api/admin/settings",
    operation_id = "settings_get",
    tag = "admin",
    responses((status = 200, description = "OK", body = Settings))
)]
pub(crate) async fn get(
    _: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Json<Settings>, ApiError> {
    store::load(&state.db).await.map(Json)
}

/// `PUT /api/admin/settings`: saves the sections given, then sends `settings.changed` with their
/// names. A value out of its range is a 422 `invalid_request` and saves nothing.
#[utoipa::path(
    put,
    path = "/api/admin/settings",
    operation_id = "settings_put",
    tag = "admin",
    request_body = Change,
    responses((status = 200, description = "Every setting, after the change", body = Settings))
)]
pub(crate) async fn put(
    _: RequireAdmin,
    State(state): State<AppState>,
    Json(change): Json<Change>,
) -> Result<Json<Settings>, ApiError> {
    if change
        .lyrics
        .is_some_and(|s| s.storage == LyricsStorage::External)
        && state.lyrics_dir.is_none()
    {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
            "lyrics.storage: configure lyrics_dir before choosing external storage",
        ));
    }
    let values = store::values(&change)
        .map_err(|e| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", e))?;
    melodico_core::settings::save(&state.db, &values)
        .await
        .map_err(ApiError::internal)?;
    let sections: Vec<&str> = [
        ("library", change.library.is_some()),
        ("backup", change.backup.is_some()),
        ("deezer", change.deezer.is_some()),
        ("openlibrary", change.openlibrary.is_some()),
        (LYRICS, change.lyrics.is_some()),
        ("radio", change.radio.is_some()),
        ("ai", change.ai.is_some()),
    ]
    .into_iter()
    .filter_map(|(name, given)| given.then_some(name))
    .collect();
    state.events.publish(
        "settings.changed",
        Audience::All,
        &json!({ "sections": sections }),
    );
    store::load(&state.db).await.map(Json)
}

#[cfg(test)]
mod tests;

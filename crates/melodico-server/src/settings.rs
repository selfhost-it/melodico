//! `GET` and `PUT /api/admin/settings`: the settings an admin changes from the UI, kept in the
//! `settings` table; `melodico.toml` is never written. The scheduler, the backup, the scan
//! and Deezer read them where they use them, so a change applies without a restart; the file
//! watcher reads its own at start. See docs/settings.md.

mod object;
pub(crate) mod preview;
mod storage;
mod store;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use melodico_core::ai::usage::Limits;
use melodico_core::db::Db;
use melodico_core::events::Audience;
use melodico_core::settings::storage::{Category, Destination};
use serde::{Deserialize, Serialize};
use serde_json::json;

use self::object::Object;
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
    storage: melodico_core::settings::storage::StorageSettings,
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

/// New installations start with playback lookup. Local lyrics work in every mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LyricsSettings {
    pub mode: LyricsMode,
}

/// The settings observed together before and after a lookup.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct LyricsOptions {
    pub mode: LyricsMode,
    pub storage: Destination,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case", try_from = "String")]
pub(crate) enum LyricsMode {
    #[default]
    Off,
    OnDemand,
    Automatic,
}

impl TryFrom<String> for LyricsMode {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "off" => Ok(Self::Off),
            "on_demand" => Ok(Self::OnDemand),
            "automatic" => Ok(Self::Automatic),
            _ => Err("expected off, on_demand or automatic"),
        }
    }
}

const LYRICS: &str = "lyrics";
const LYRICS_MODE: &str = "lyrics.mode";

fn mode(value: Option<String>) -> LyricsMode {
    value
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

pub(crate) async fn lyrics_mode(db: &Db) -> Result<LyricsMode, ApiError> {
    melodico_core::settings::value(db, LYRICS_MODE)
        .await
        .map(mode)
        .map_err(ApiError::internal)
}

/// Read both independent settings in one snapshot, including after an in-flight lookup.
pub(crate) async fn lyrics(db: &Db) -> Result<LyricsOptions, ApiError> {
    let mut tx = db.read().begin().await.map_err(ApiError::internal)?;
    let mode = melodico_core::settings::value_on(&mut tx, LYRICS_MODE)
        .await
        .map(mode)
        .map_err(ApiError::internal)?;
    let storage = Category::MusicLyrics
        .read(&mut tx)
        .await
        .map_err(ApiError::internal)?;
    tx.commit().await.map_err(ApiError::internal)?;
    Ok(LyricsOptions { mode, storage })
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
#[serde(rename_all = "lowercase", try_from = "String")]
pub(crate) enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl TryFrom<String> for Day {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "monday" => Ok(Self::Monday),
            "tuesday" => Ok(Self::Tuesday),
            "wednesday" => Ok(Self::Wednesday),
            "thursday" => Ok(Self::Thursday),
            "friday" => Ok(Self::Friday),
            "saturday" => Ok(Self::Saturday),
            "sunday" => Ok(Self::Sunday),
            _ => Err("expected a lowercase weekday name"),
        }
    }
}

/// Each supplied section replaces its own. Storage changes only the supplied categories.
#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = SettingsChange)]
pub(crate) struct Change {
    #[serde(default, deserialize_with = "object::nullable_section")]
    pub library: Option<Library>,
    #[serde(default, deserialize_with = "object::nullable_section")]
    pub backup: Option<Backup>,
    #[serde(default, deserialize_with = "object::nullable_section")]
    pub deezer: Option<Deezer>,
    #[serde(default, deserialize_with = "object::nullable_section")]
    pub openlibrary: Option<OpenLibrary>,
    #[serde(default, deserialize_with = "object::section")]
    #[schema(nullable = false)]
    pub lyrics: Option<LyricsSettings>,
    #[serde(default, deserialize_with = "object::section")]
    #[schema(nullable = false)]
    storage: Option<storage::StorageChange>,
    /// Copy local data only for categories now moving from internal storage to a folder.
    #[serde(default)]
    export_existing: bool,
    #[serde(default, deserialize_with = "object::nullable_section")]
    pub radio: Option<Radio>,
    #[serde(default, deserialize_with = "object::nullable_section")]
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
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Json(Object(change)): Json<Object<Change>>,
) -> Result<Json<Settings>, ApiError> {
    let mut values = store::values(&change)
        .map_err(|e| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", e))?;
    if let Some(storage) = &change.storage {
        storage.allowed(&admin)?;
        let changes = storage
            .values(&state)
            .map_err(|e| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", e))?;
        values.extend(changes);
    }
    if change.export_existing {
        let storage = change.storage.as_ref().ok_or_else(|| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_request",
                "Storage change required",
            )
        })?;
        let _guard = melodico_core::settings::exclusive(&state.db).await;
        let categories = storage.moving(&state).await?;
        crate::admin::transfer::start(&state, admin.user_id, values, categories).await?;
    } else {
        melodico_core::settings::save(&state.db, &values)
            .await
            .map_err(ApiError::internal)?;
    }
    let sections: Vec<&str> = [
        ("library", change.library.is_some()),
        ("backup", change.backup.is_some()),
        ("deezer", change.deezer.is_some()),
        ("openlibrary", change.openlibrary.is_some()),
        (LYRICS, change.lyrics.is_some()),
        ("storage", change.storage.is_some()),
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

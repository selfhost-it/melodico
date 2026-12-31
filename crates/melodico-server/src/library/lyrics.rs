//! Local-first song lyrics. Only a POST may contact the configured service.
pub(crate) mod batch;
pub(crate) mod replace;
use crate::error::ApiError;
use crate::settings::{self, LyricsMode};
use crate::{AppState, auth::CurrentUser};
use axum::Json;
use axum::extract::{Path, Query, State};
use melodico_core::db::Db;
use melodico_core::library::{
    Error,
    lyrics::{self, ResultKind, Source},
};
use melodico_core::metrics::caches::Reuse;
use melodico_core::settings::storage::Destination;
use melodico_providers::lrclib::Lrclib;
use melodico_providers::lrclib::Record;
use melodico_scanner::lyrics::{self as files, Line};
use replace::Previews;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Arc};
use tokio::sync::{Mutex, Semaphore};

/// Jobs and player requests share the same local read budget, fetch lock
/// and rate-limited provider, without retaining a reference to the jobs.
#[derive(Clone)]
pub struct LyricsService {
    db: Db,
    music_dir: Option<PathBuf>,
    lyrics_dir: Option<PathBuf>,
    pub reads: Arc<Semaphore>,
    fetch: Arc<Mutex<Previews>>,
    plans: Arc<batch::BatchPlans>,
    lrclib: Arc<Lrclib>,
}

impl LyricsService {
    pub async fn new(
        db: &Db,
        music_dir: Option<PathBuf>,
        lyrics_dir: Option<PathBuf>,
        lrclib: Arc<Lrclib>,
    ) -> Result<Self, String> {
        if let Some(deadline) = lyrics::batch::retry_at(db)
            .await
            .map_err(|e| e.to_string())?
        {
            let now = jiff::Timestamp::now().as_millisecond();
            if let Ok(ms) = u64::try_from(deadline.saturating_sub(now)) {
                lrclib
                    .restore_delay(std::time::Duration::from_millis(ms))
                    .await;
            }
        }
        Ok(Self {
            db: db.clone(),
            music_dir,
            lyrics_dir,
            reads: Arc::new(Semaphore::new(2)),
            fetch: Arc::default(),
            plans: Arc::default(),
            lrclib,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LyricsStatus {
    Found,
    Missing,
    Instrumental,
    Unavailable,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LyricsSource {
    Embedded,
    Album,
    External,
    Lrclib,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct Lyrics {
    pub status: LyricsStatus,
    #[schema(required = true)]
    source: Option<LyricsSource>,
    pub lines: Vec<Line>,
    pub synced: bool,
    mode: LyricsMode,
    can_fetch: bool,
    can_search: bool,
    /// Absolute change in recording duration when it exceeds one second.
    #[serde(skip_serializing_if = "Option::is_none")]
    timing_warning_ms: Option<u64>,
    #[serde(skip)]
    revision: Option<String>,
    #[serde(skip)]
    recording: Option<String>,
}

impl Lyrics {
    fn for_user(mut self, user: CurrentUser) -> Self {
        if !user.is_admin() {
            self.can_search = false;
            self.timing_warning_ms = None;
        }
        self
    }

    fn empty(mode: LyricsMode) -> Self {
        Self {
            status: LyricsStatus::Missing,
            source: None,
            lines: vec![],
            synced: false,
            mode,
            can_fetch: false,
            can_search: false,
            timing_warning_ms: None,
            revision: None,
            recording: None,
        }
    }

    fn set(&mut self, source: LyricsSource, lines: Vec<Line>) {
        self.status = LyricsStatus::Found;
        self.source = Some(source);
        self.synced = lines.first().is_some_and(|line| line.start.is_some());
        self.lines = lines;
        self.can_fetch = false;
    }
}

fn local(
    root: &std::path::Path,
    mirror: Option<&std::path::Path>,
    item: &Source,
    mode: LyricsMode,
) -> Result<Lyrics, Error> {
    let path = std::path::Path::new(&item.path);
    let mut result = Lyrics::empty(mode);
    let file = match files::open_audio(root, path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Error::NotFound),
        Err(_) => {
            result.status = LyricsStatus::Unavailable;
            return Ok(result);
        }
    };
    let audio = file.metadata().ok();
    let embedded = files::embedded(file);
    if !embedded.is_empty() {
        result.set(LyricsSource::Embedded, embedded);
        return Ok(result);
    }
    let cached = item
        .body
        .as_deref()
        .and_then(|s| serde_json::from_str::<Vec<Line>>(s).ok());
    let preferred = item.preferred_path.as_deref().map(std::path::Path::new);
    let sidecar = preferred
        .and_then(|selected| files::explicit(root, path, selected))
        .map(|file| (LyricsSource::Album, file))
        .or_else(|| {
            if item.ambiguous {
                return None;
            }
            files::sidecar(root, path)
                .map(|file| (LyricsSource::Album, file))
                .or_else(|| {
                    mirror
                        .and_then(|m| files::mirror_sidecar(m, path))
                        .map(|file| (LyricsSource::External, file))
                })
        })
        .and_then(|(origin, file)| {
            let unchanged = file.matches_baseline(item.baseline.as_deref());
            result.revision = Some(file.revision);
            (!unchanged).then_some((origin, file.lines))
        });
    let saved_source = match item.origin.as_deref() {
        Some("album") => LyricsSource::Album,
        Some("external") => LyricsSource::External,
        _ => LyricsSource::Lrclib,
    };
    if let Some((source, lines)) = sidecar {
        // A manually edited copy is now a local source.
        let origin = if cached.as_ref() == Some(&lines) {
            saved_source
        } else {
            source
        };
        result.set(origin, lines);
    } else if let Some(lines) = cached {
        Reuse::Hit.lyrics();
        result.set(saved_source, lines);
    } else if item.instrumental {
        Reuse::Hit.lyrics();
        result.source = Some(saved_source);
        result.status = LyricsStatus::Instrumental;
    } else {
        if item.waiting {
            Reuse::Negative.lyrics();
            result.source = Some(LyricsSource::Lrclib);
        } else if item.body.is_some() {
            Reuse::Invalid.lyrics();
        } else {
            Reuse::Miss.lyrics();
        }
        result.can_fetch =
            mode != LyricsMode::Off && !item.waiting && !item.ambiguous && item.searchable();
    }
    if result.can_fetch {
        result.recording = audio.and_then(|file| batch::signature(item, &file));
    }
    result.can_search = !item.ambiguous
        && mode != LyricsMode::Off
        && item.searchable()
        && result.status == LyricsStatus::Found;
    result.timing_warning_ms = item
        .recorded_ms
        .map(|ms| ms.abs_diff(item.duration_ms))
        .filter(|delta| result.synced && *delta > 1000);
    Ok(result)
}

async fn read(state: &LyricsService, id: i64, mode: LyricsMode) -> Result<(Source, Lyrics), Error> {
    let permit = state
        .reads
        .clone()
        .acquire_owned()
        .await
        .map_err(|e| Error::Internal(e.to_string()))?;
    let item = lyrics::source(&state.db, id).await?;
    let music = state.music_dir.clone().ok_or(Error::NotFound)?;
    let mirror = state.lyrics_dir.clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let result = local(&music, mirror.as_deref(), &item, mode)?;
        Ok((item, result))
    })
    .await
    .map_err(|e| Error::Internal(e.to_string()))?
}

/// Also used by `OpenSubsonic`. Reading is always offline.
pub(crate) async fn offline(state: &AppState, id: i64, mode: LyricsMode) -> Result<Lyrics, Error> {
    Ok(read(&state.lyrics, id, mode).await?.1)
}

#[utoipa::path(
    get, path = "/api/tracks/{id}/lyrics", operation_id = "tracks_lyrics", tag = "library",
    params(("id" = i64, Path)),
    responses((status = 200, body = Lyrics), (status = 403, description = "Music access required"),
        (status = 404, description = "Missing track"))
)]
pub(crate) async fn show(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Lyrics>, ApiError> {
    let mode = settings::lyrics_mode(&state.db).await?;
    Ok(Json(offline(&state, id, mode).await?.for_user(user)))
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fetch {
    /// Set only for automatic lookups when playback starts. Omit for a deliberate user action.
    #[param(inline)]
    trigger: Option<Trigger>,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Trigger {
    Play,
}

#[utoipa::path(
    post, path = "/api/tracks/{id}/lyrics", operation_id = "tracks_lyrics_fetch", tag = "library",
    params(("id" = i64, Path), Fetch),
    responses((status = 200, body = Lyrics), (status = 403, description = "Music access required"),
        (status = 404, description = "Missing track"))
)]
pub(crate) async fn fetch(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(request): Query<Fetch>,
) -> Result<Json<Lyrics>, ApiError> {
    // Check the cache inside the lock. Simultaneous listeners issue one upstream request.
    let _guard = state.lyrics.fetch.lock().await;
    let options = settings::lyrics(&state.db).await?;
    let (item, mut result) = read(&state.lyrics, id, options.mode).await?;
    if !result.can_fetch || (request.trigger.is_some() && options.mode != LyricsMode::Automatic) {
        return Ok(Json(result.for_user(user)));
    }
    let (Some(artist), Some(title)) = (&item.artist, &item.title) else {
        return Ok(Json(result.for_user(user)));
    };
    let remote = state
        .lyrics
        .lrclib
        .lookup(
            artist,
            title,
            item.album.as_deref(),
            (item.duration_ms + 500) / 1000,
        )
        .await;
    let _album = melodico_scanner::sync::lock(item.album_id).await;
    let latest = settings::lyrics(&state.db).await?;
    let (current, now) = read(&state.lyrics, id, latest.mode).await?;
    if latest != options
        || !now.can_fetch
        || item.fingerprint != current.fingerprint
        || item.path != current.path
        || item.album_id != current.album_id
    {
        return Ok(Json(now.for_user(user)));
    }
    let encoded;
    let kind = match remote {
        Err(_) => {
            result.status = LyricsStatus::Unavailable;
            return Ok(Json(result.for_user(user)));
        }
        Ok(None) => {
            result.source = Some(LyricsSource::Lrclib);
            ResultKind::Missing
        }
        Ok(Some(record)) if record.instrumental => {
            result.source = Some(LyricsSource::Lrclib);
            result.status = LyricsStatus::Instrumental;
            ResultKind::Instrumental
        }
        Ok(Some(record)) => {
            let Some(lines) = provider_lines(record) else {
                result.status = LyricsStatus::Unavailable;
                return Ok(Json(result.for_user(user)));
            };
            result.set(LyricsSource::Lrclib, lines);
            encoded = serde_json::to_string(&result.lines).map_err(ApiError::internal)?;
            ResultKind::Found(&encoded)
        }
    };
    let folder =
        options.storage == Destination::Album && (user.is_admin() || request.trigger.is_some());
    if !lyrics::store(&state.db, id, &item, kind, folder, None).await? {
        return Err(Error::NotFound.into());
    }
    result.can_fetch = false;
    result.can_search = result.status == LyricsStatus::Found;
    if folder && let Some(root) = state.music_dir.as_deref() {
        files::flush(&state.db, root, id)
            .await
            .map_err(ApiError::internal)?;
    }
    Ok(Json(result.for_user(user)))
}

fn provider_lines(record: Record) -> Option<Vec<Line>> {
    [record.synced_lyrics, record.plain_lyrics]
        .iter()
        .flatten()
        .map(|s| files::parse(s))
        .find(|lines| !lines.is_empty())
}

//! Local-first song lyrics. Only a POST may contact the configured service.
use crate::AppState;
use crate::error::ApiError;
use crate::settings::{self, LyricsMode, LyricsStorage};
use axum::Json;
use axum::extract::{Path, Query, State};
use melodico_core::library::{
    Error,
    lyrics::{self, ResultKind, Source},
};
use melodico_scanner::lyrics::{self as files, Line};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
}

impl Lyrics {
    fn empty(mode: LyricsMode) -> Self {
        Self {
            status: LyricsStatus::Missing,
            source: None,
            lines: vec![],
            synced: false,
            mode,
            can_fetch: false,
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
    let embedded = files::embedded(file);
    if !embedded.is_empty() {
        result.set(LyricsSource::Embedded, embedded);
        return Ok(result);
    }
    let cached = item
        .body
        .as_deref()
        .and_then(|s| serde_json::from_str::<Vec<Line>>(s).ok());
    let sidecar = files::read_sidecar(root, path)
        .map(|lines| (LyricsSource::Album, lines))
        .or_else(|| {
            mirror
                .and_then(|m| files::read_mirror(m, path))
                .map(|l| (LyricsSource::External, l))
        });
    if let Some((source, lines)) = sidecar {
        // A manually edited copy is now a local source.
        let origin = if cached.as_ref() == Some(&lines) {
            LyricsSource::Lrclib
        } else {
            source
        };
        result.set(origin, lines);
    } else if let Some(lines) = cached {
        result.set(LyricsSource::Lrclib, lines);
    } else if item.instrumental {
        result.source = Some(LyricsSource::Lrclib);
        result.status = LyricsStatus::Instrumental;
    } else {
        if item.waiting {
            result.source = Some(LyricsSource::Lrclib);
        }
        result.can_fetch = mode != LyricsMode::Off
            && !item.waiting
            && item.artist.as_ref().is_some_and(|s| !s.trim().is_empty())
            && item.title.as_ref().is_some_and(|s| !s.trim().is_empty());
    }
    Ok(result)
}

async fn read(state: &AppState, id: i64, mode: LyricsMode) -> Result<(Source, Lyrics), Error> {
    let permit = state
        .lyrics_reads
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
    Ok(read(state, id, mode).await?.1)
}

#[utoipa::path(
    get, path = "/api/tracks/{id}/lyrics", operation_id = "tracks_lyrics", tag = "library",
    params(("id" = i64, Path)),
    responses((status = 200, body = Lyrics), (status = 403, description = "Music access required"),
        (status = 404, description = "Missing track"))
)]
pub(crate) async fn show(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Lyrics>, ApiError> {
    let mode = settings::lyrics(&state.db).await?.mode;
    Ok(Json(offline(&state, id, mode).await?))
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
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(request): Query<Fetch>,
) -> Result<Json<Lyrics>, ApiError> {
    // Check the cache inside the lock. Simultaneous listeners issue one upstream request.
    let _guard = state.lyrics_fetch.lock().await;
    let options = settings::lyrics(&state.db).await?;
    let (item, mut result) = read(&state, id, options.mode).await?;
    if !result.can_fetch || (request.trigger.is_some() && options.mode != LyricsMode::Automatic) {
        return Ok(Json(result));
    }
    let (Some(artist), Some(title)) = (&item.artist, &item.title) else {
        return Ok(Json(result));
    };
    let remote = state
        .lrclib
        .lookup(
            artist,
            title,
            item.album.as_deref(),
            (item.duration_ms + 500) / 1000,
        )
        .await;
    let latest = settings::lyrics(&state.db).await?;
    let (current, now) = read(&state, id, latest.mode).await?;
    if latest != options
        || !now.can_fetch
        || item.fingerprint != current.fingerprint
        || item.path != current.path
    {
        return Ok(Json(now));
    }
    let encoded;
    let kind = match remote {
        Err(_) => {
            result.status = LyricsStatus::Unavailable;
            return Ok(Json(result));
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
            let lines = [record.synced_lyrics, record.plain_lyrics]
                .iter()
                .flatten()
                .map(|s| files::parse(s))
                .find(|lines| !lines.is_empty());
            let Some(lines) = lines else {
                result.status = LyricsStatus::Unavailable;
                return Ok(Json(result));
            };
            result.set(LyricsSource::Lrclib, lines);
            encoded = serde_json::to_string(&result.lines).map_err(ApiError::internal)?;
            ResultKind::Found(&encoded)
        }
    };
    if !lyrics::store(&state.db, id, &item, kind).await? {
        return Err(Error::NotFound.into());
    }
    result.can_fetch = false;
    if result.status == LyricsStatus::Found {
        save_copy(
            &state,
            options.storage,
            PathBuf::from(item.path),
            &result.lines,
        )
        .await;
    }
    Ok(Json(result))
}

/// The database is the fallback even on a read-only mount or a full sidecar volume.
async fn save_copy(state: &AppState, storage: LyricsStorage, path: PathBuf, lines: &[Line]) {
    let destination = match storage {
        LyricsStorage::Album => state.music_dir.clone(),
        LyricsStorage::External => state.lyrics_dir.clone(),
        LyricsStorage::Data => return,
    };
    if let Some(root) = destination {
        let lines = lines.to_vec();
        let write =
            move || files::write_sidecar(&root, &path, &lines, storage == LyricsStorage::External);
        if !matches!(tokio::task::spawn_blocking(write).await, Ok(Ok(()))) {
            tracing::warn!(
                "could not save lyrics beside the track or in the mirror; kept the cached copy"
            );
        }
    }
}

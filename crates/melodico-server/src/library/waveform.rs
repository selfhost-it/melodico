//! Waveforms are cached on demand. A listener waiting for one never occupies a transcode slot.
use super::stream::{inside, not_found};
use crate::AppState;
use crate::error::ApiError;
use axum::Json;
use axum::extract::{Path, State};
use melodico_core::library::waveform::{self, Source};
use melodico_core::metrics::caches::{Cache, Reuse};
use std::path::PathBuf;

#[derive(serde::Serialize, utoipa::ToSchema)]
pub(crate) struct Waveform {
    /// The 56 RMS levels from 0 to 100 relative to the loudest bar, or null if unavailable.
    #[schema(required = true)]
    bars: Option<Vec<u8>>,
}

async fn source(state: &AppState, id: i64) -> Result<Option<(Source, PathBuf)>, ApiError> {
    let item = waveform::source(&state.db, id).await?;
    let root = state
        .music_dir
        .as_ref()
        .filter(|_| inside(&item.path))
        .ok_or_else(not_found)?;
    let path = root.join(&item.path);
    match tokio::fs::try_exists(&path).await {
        Ok(true) => Ok(Some((item, path))),
        Ok(false) => Err(not_found()),
        // The folder may have become unreadable since the scan. Ignore cached bars too.
        Err(_) => Ok(None),
    }
}

/// One calculation at a time for the server. Closing the panel leaves a running
/// job to finish and save its result for the next listener.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}/waveform",
    operation_id = "tracks_waveform",
    tag = "library",
    params(("id" = i64, Path)),
    responses(
        (status = 200, description = "OK", body = Waveform),
        (status = 403, description = "Music library unavailable to this user"),
        (status = 404, description = "Missing track")
    )
)]
pub(crate) async fn show(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Waveform>, ApiError> {
    let Some((item, _)) = source(&state, id).await? else {
        return Ok(Json(Waveform { bars: None }));
    };
    if item.bars.is_some() {
        Cache::Waveform.lookup(Reuse::Hit);
        return Ok(Json(Waveform { bars: item.bars }));
    }
    let guard = tokio::select! {
        () = state.stopping.cancelled() => return Ok(Json(Waveform { bars: None })),
        guard = Cache::Waveform.wait_for(state.waveforms.clone().lock_owned()) => guard,
    };
    tokio::spawn(async move {
        let _guard = guard;
        let Some((item, path)) = source(&state, id).await? else {
            return Ok(Json(Waveform { bars: None }));
        };
        if item.bars.is_some() {
            Cache::Waveform.lookup(Reuse::Hit);
            return Ok(Json(Waveform { bars: item.bars }));
        }
        Cache::Waveform.lookup(Reuse::Miss);
        let calculate =
            melodico_media::waveform::calculate(&state.ffmpeg_path, &path, item.duration_ms);
        let calculated = tokio::select! {
            () = state.stopping.cancelled() => None,
            bars = calculate => bars,
        };
        let bars = match calculated {
            Some(data) if waveform::store(&state.db, id, &item.fingerprint, &data).await? => {
                Some(data.to_vec())
            }
            _ => None,
        };
        Ok(Json(Waveform { bars }))
    })
    .await
    .map_err(ApiError::internal)?
}

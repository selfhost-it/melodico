//! Only the confirmed, locally selected recordings can enter a batch.
mod worker;
use super::{LyricsStatus, Source, local};
use crate::{
    AppState,
    admin::{self, JobStarted},
    auth::CurrentUser,
    error::ApiError,
    settings::{self, LyricsMode},
};
use axum::{Json, extract::State, http::StatusCode};
use melodico_core::{
    jobs::Trigger,
    library::{
        Error,
        lyrics::{self, Counts},
    },
    settings::storage::Destination,
};
use melodico_scanner::covers;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::os::unix::fs::MetadataExt;
use tokio::sync::Mutex;

use melodico_core::library::lyrics::batch::{self as queue, KIND, LyricsBatch};

/// A single snapshot for the whole library. Keep only recording ids and
/// signatures, never another copy of the metadata or lyrics.
#[derive(Default)]
pub(super) struct BatchPlans {
    counting: Mutex<()>,
    selection: Mutex<Option<Selection>>,
}

struct Selection {
    revision: String,
    storage: Destination,
    tracks: Vec<(i64, String)>,
}

/// Recheck the exact recording and the original metadata before sending them.
pub(super) fn signature(item: &Source, file: &std::fs::Metadata) -> Option<String> {
    // Match the open audio descriptor against the last scan. Include subsecond
    // times and the inode to detect a same-size replacement between the checks.
    if u64::try_from(item.file_size).ok()? != file.len() || item.file_mtime != file.mtime() {
        return None;
    }
    let identity = (
        (
            file.dev(),
            file.ino(),
            file.len(),
            file.mtime(),
            file.mtime_nsec(),
            file.ctime(),
            file.ctime_nsec(),
        ),
        &item.fingerprint,
        &item.artist,
        &item.title,
        &item.album,
        item.duration_ms,
    );
    Some(covers::hash(
        &serde_json::to_vec(&identity).expect("recording serializes"),
    ))
}

/// An estimate for Library health. Only an explicit preview reads files from disk.
#[utoipa::path(
    get, path="/api/admin/lyrics/batch/counts",operation_id="lyrics_counts",tag="admin",
    responses((status=200,body=Counts),(status=403,description="Music administrator required"))
)]
pub(crate) async fn counts(State(state): State<AppState>) -> Result<Json<Counts>, ApiError> {
    Ok(Json(lyrics::counts(&state.db).await?))
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct LyricsSummary {
    counts: Counts,
    enabled: bool,
    storage: Destination,
    revision: String,
}

#[derive(Default)]
struct Inventory {
    counts: Counts,
    tracks: Vec<(i64, String)>,
}

impl Inventory {
    fn include(&mut self, item: &Source, result: Result<super::Lyrics, Error>) {
        let c = &mut self.counts;
        c.total += 1;
        match result {
            Ok(lyrics) if lyrics.status == LyricsStatus::Found => {
                if lyrics.synced {
                    c.synced += 1;
                } else {
                    c.plain += 1;
                }
            }
            Ok(lyrics) if lyrics.status == LyricsStatus::Instrumental => c.instrumental += 1,
            other => {
                c.missing += 1;
                if item.waiting {
                    c.recent += 1;
                } else if !item.searchable() {
                    c.untagged += 1;
                } else if let Some(recording) = other.ok().and_then(|lyrics| lyrics.recording) {
                    c.todo += 1;
                    self.tracks.push((item.id, recording));
                } else {
                    c.unavailable += 1;
                }
            }
        }
    }

    async fn read(state: &AppState) -> Result<Self, ApiError> {
        let music = state.music_dir.as_ref().ok_or(Error::NotFound)?;
        let mut inventory = Self::default();
        let mut from = 0;
        loop {
            let page = lyrics::sources(&state.db, from).await?;
            let Some(last) = page.last() else {
                break;
            };
            let next = last.id.checked_add(1);
            let root = music.clone();
            let mirror = state.lyrics_dir.clone();
            let permit = state
                .lyrics
                .reads
                .clone()
                .acquire_owned()
                .await
                .map_err(ApiError::internal)?;
            inventory = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                for item in page {
                    // Show the same potential count when the service is off.
                    let available = local(&root, mirror.as_deref(), &item, LyricsMode::OnDemand);
                    inventory.include(&item, available);
                }
                inventory
            })
            .await
            .map_err(ApiError::internal)?;
            let Some(id) = next else {
                break;
            };
            from = id;
        }
        Ok(inventory)
    }
}

/// Read the original tags, local files and saved results without contacting LRCLIB.
#[utoipa::path(
    get, path="/api/admin/lyrics/batch",operation_id="lyrics_summary",tag="admin",
    responses((status=200,body=LyricsSummary),(status=403,description="Music administrator required"))
)]
pub(crate) async fn summary(
    State(state): State<AppState>,
) -> Result<Json<LyricsSummary>, ApiError> {
    let _count = state.lyrics.plans.counting.lock().await;
    let Inventory { counts, tracks } = Inventory::read(&state).await?;
    let options = settings::lyrics(&state.db).await?;
    let storage = options.storage;
    let revision =
        covers::hash(&serde_json::to_vec(&(storage, &tracks)).map_err(ApiError::internal)?);
    *state.lyrics.plans.selection.lock().await = Some(Selection {
        revision: revision.clone(),
        storage,
        tracks,
    });
    Ok(Json(LyricsSummary {
        counts,
        enabled: options.mode != LyricsMode::Off,
        storage,
        revision,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LyricsBatchRequest {
    confirm: bool,
    revision: Option<String>,
    resume: Option<i64>,
}

fn stale() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "lyrics_changed",
        "Check the current summary before starting",
    )
}

#[utoipa::path(
    post,path="/api/admin/lyrics/batch",operation_id="lyrics_batch_start",tag="admin",
    request_body=LyricsBatchRequest,
    responses((status=202,body=JobStarted),(status=403,description="Music administrator and enabled lookup required"),
        (status=409,description="Summary changed or a search is running"),(status=422,description="Confirmation required"))
)]
pub(crate) async fn start(
    user: CurrentUser,
    State(state): State<AppState>,
    Json(request): Json<LyricsBatchRequest>,
) -> Result<(StatusCode, Json<JobStarted>), ApiError> {
    if !request.confirm {
        return Err(Error::Invalid("Confirm the online search").into());
    }
    let mut selection = state.lyrics.plans.selection.lock().await;
    let options = settings::lyrics(&state.db).await?;
    if options.mode == LyricsMode::Off {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "lyrics_disabled",
            "LRCLIB is disabled",
        ));
    }
    let last = queue::status(&state.db).await?;
    if last.as_ref().is_some_and(|job| job.state == "running") {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "job_running",
            "A lyrics search is running",
        ));
    }
    let stopped = last.filter(|job| job.counters.done < job.counters.total);
    let params = match (request.revision, request.resume, stopped) {
        (Some(revision), None, None) => {
            let plan = selection
                .as_ref()
                .filter(|s| {
                    s.storage == options.storage && s.revision == revision && !s.tracks.is_empty()
                })
                .ok_or_else(stale)?;
            let tracks = serde_json::to_string(&plan.tracks).map_err(ApiError::internal)?;
            json!({"user":user.user_id,"tracks":tracks})
        }
        (None, Some(id), Some(job)) if id == job.id => json!({"user":user.user_id}),
        _ => return Err(stale()),
    };
    let started = admin::start_with(&state.jobs, KIND, Trigger::User(user.user_id), params).await?;
    selection.take();
    Ok(started)
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct LyricsBatchStatus {
    #[schema(required = true)]
    job: Option<LyricsBatch>,
    enabled: bool,
}

#[utoipa::path(
    get,path="/api/admin/lyrics/batch/status",operation_id="lyrics_batch_status",tag="admin",
    responses((status=200,body=LyricsBatchStatus),(status=403,description="Music administrator required"))
)]
pub(crate) async fn status(
    State(state): State<AppState>,
) -> Result<Json<LyricsBatchStatus>, ApiError> {
    Ok(Json(LyricsBatchStatus {
        job: queue::status(&state.db).await?,
        enabled: settings::lyrics_mode(&state.db).await? != LyricsMode::Off,
    }))
}

#[utoipa::path(
    delete,path="/api/admin/lyrics/batch",operation_id="lyrics_batch_stop",tag="admin",
    responses((status=202,description="Stop requested"),(status=404,description="No running search"))
)]
pub(crate) async fn stop(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    if state.jobs.cancel(KIND).await {
        Ok(StatusCode::ACCEPTED)
    } else {
        Err(Error::NotFound.into())
    }
}

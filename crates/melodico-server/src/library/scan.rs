//! The scan of the library: start it ("Scansiona ora"), stop it ("Interrompi"), and see
//! how it goes. The progress comes as `job.progress` events; see docs/scan.md.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use melodico_core::jobs::Trigger;
use melodico_scanner::job::{self, KIND};
use serde::Deserialize;
use serde_json::json;

use crate::AppState;
use crate::admin::{JobStarted, internal, start, start_with};
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// What a scan walks: one folder of the music folder ("Riscansiona cartella"), else all.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub(crate) struct ScanRequest {
    /// Relative to the music folder, `/` between names; empty for the whole music folder.
    #[serde(default)]
    folder: String,
}

/// `POST /api/library/scan`: a scan of the whole music folder now, or of `folder` only. 202 with its
/// `job_id`, or 409 `job_running` while a scan runs; a folder out of the music folder is 400
/// `invalid_path`, one that is not there 404 `not_found`.
#[utoipa::path(
    post,
    path = "/api/library/scan",
    operation_id = "scan_scan",
    tag = "library",
    request_body = Option<ScanRequest>,
    responses((status = 202, description = "The scan started", body = JobStarted))
)]
pub(crate) async fn scan(
    user: CurrentUser,
    State(state): State<AppState>,
    request: Option<Json<ScanRequest>>,
) -> Result<(StatusCode, Json<JobStarted>), ApiError> {
    let folder = request.map_or_default(|Json(r)| r.folder);
    let folder = folder.trim_end_matches('/');
    if folder.is_empty() {
        return start(&state.jobs, KIND, user.user_id).await;
    }
    let root = state
        .music_dir
        .as_deref()
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such folder"))?;
    let (real, root) = super::folders::resolve(root, folder)?;
    // The scan does not follow links: a link inside the music folder scans the folder it points to.
    let folder = real
        .strip_prefix(&root)
        .ok()
        .and_then(|p| p.to_str())
        .unwrap_or(folder);
    if folder.is_empty() {
        return start(&state.jobs, KIND, user.user_id).await;
    }
    let params = json!({ "folders": [folder] });
    start_with(&state.jobs, KIND, Trigger::Folder(user.user_id), params).await
}

/// `DELETE /api/library/scan`: stops the running scan after its current batch. 202, or 404
/// `not_found` when no scan runs.
#[utoipa::path(
    delete,
    path = "/api/library/scan",
    operation_id = "scan_stop",
    tag = "library",
    responses((status = 202, description = "The scan stops after its current batch"))
)]
pub(crate) async fn stop(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    if state.jobs.cancel(KIND).await {
        Ok(StatusCode::ACCEPTED)
    } else {
        Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no scan is running",
        ))
    }
}

/// `GET /api/library/scan`: the scan running now, with its progress and counters, and the last
/// one that ended. Admins also get the last full scan and its guard results.
#[utoipa::path(
    get,
    path = "/api/library/scan",
    operation_id = "scan_status",
    tag = "library",
    responses((status = 200, description = "OK", body = job::State))
)]
pub(crate) async fn status(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<job::State>, ApiError> {
    let scans = if user.is_admin() {
        job::admin_state(&state.db).await
    } else {
        job::state(&state.db).await
    };
    scans.map(Json).map_err(internal)
}

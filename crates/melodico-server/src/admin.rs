//! What only an admin may do: run a backup, an export or an update of the radio catalog now, see
//! the update running, download the export, confirm the removal of tracks a scan refused.

pub(crate) mod health;
pub(crate) mod incomplete;
pub(crate) mod issues;
pub(crate) mod library_access;
pub(crate) mod recordings;
pub(crate) mod resolution;
pub(crate) mod retry;
pub(crate) mod transfer;

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use melodico_core::export;
use melodico_core::jobs::{self, Jobs, StartError, Trigger};
use melodico_scanner::{guard::Root, job};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::io::ReaderStream;

use crate::AppState;
use crate::auth::RequireAdmin;
use crate::error::ApiError;

/// `POST /api/admin/backup`: a snapshot of the database now.
#[utoipa::path(
    post,
    path = "/api/admin/backup",
    operation_id = "admin_backup",
    tag = "admin",
    responses((status = 202, description = "The job started", body = JobStarted))
)]
pub(crate) async fn backup(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
) -> Result<(StatusCode, Json<JobStarted>), ApiError> {
    start(&state.jobs, "backup", admin.user_id).await
}

/// `POST /api/admin/export`: an export of the user data now.
#[utoipa::path(
    post,
    path = "/api/admin/export",
    operation_id = "admin_export",
    tag = "admin",
    responses((status = 202, description = "The job started", body = JobStarted))
)]
pub(crate) async fn export(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
) -> Result<(StatusCode, Json<JobStarted>), ApiError> {
    start(&state.jobs, "export", admin.user_id).await
}

/// `POST /api/admin/radio/catalog`: an update of the radio catalog now ("Aggiorna ora").
#[utoipa::path(
    post,
    path = "/api/admin/radio/catalog",
    operation_id = "admin_radio_catalog",
    tag = "admin",
    responses((status = 202, description = "The job started", body = JobStarted))
)]
pub(crate) async fn radio_catalog(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
) -> Result<(StatusCode, Json<JobStarted>), ApiError> {
    start(&state.jobs, "radio_catalog", admin.user_id).await
}

/// The update of the radio catalog running now.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct CatalogUpdate {
    /// Null when no update runs.
    running: Option<jobs::Current>,
}

/// `GET /api/admin/radio/catalog`: the update of the radio catalog running now, the weekly one too,
/// for a page that has seen no `job.progress` of it yet.
#[utoipa::path(
    get,
    path = "/api/admin/radio/catalog",
    operation_id = "admin_radio_catalog_state",
    tag = "admin",
    responses((status = 200, description = "OK", body = CatalogUpdate))
)]
pub(crate) async fn radio_catalog_state(
    _: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Json<CatalogUpdate>, ApiError> {
    let running = jobs::current(&state.db, "radio_catalog")
        .await
        .map_err(internal)?;
    Ok(Json(CatalogUpdate { running }))
}

/// `GET /api/admin/export`: the newest export, as a file to save; 404 before the first.
#[utoipa::path(
    get,
    path = "/api/admin/export",
    operation_id = "admin_download",
    tag = "admin",
    responses((status = 200, description = "The last export", content_type = "application/gzip"))
)]
pub(crate) async fn download(
    _: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Response, ApiError> {
    let path = export::latest(&state.data_dir.join("exports"))
        .await
        .map_err(internal)?
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "no export yet"))?;
    let file = tokio::fs::File::open(&path).await.map_err(internal)?;
    let length = file.metadata().await.map_err(internal)?.len();
    // The name is ours: melodico-export-YYYYMMDD-HHMMSS.json.gz.
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let headers = [
        (CONTENT_TYPE, "application/gzip".to_owned()),
        (
            CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        ),
        (CONTENT_LENGTH, length.to_string()),
    ];
    Ok((headers, Body::from_stream(ReaderStream::new(file))).into_response())
}

/// The scan whose loss the admin reviewed.
#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct ConfirmRemoval {
    job_id: i64,
    /// Required for music. The recovery period shown in the dialog.
    missing_days: Option<i64>,
}

/// Confirm a specific refusal and rescan now. With no body, approve the next full music scan.
#[utoipa::path(
    post,
    path = "/api/admin/library/confirm-removal",
    operation_id = "admin_confirm_removal",
    tag = "admin",
    request_body = Option<ConfirmRemoval>,
    responses(
        (status = 202, description = "The full scan started", body = JobStarted),
        (status = 204, description = "Approved for the next full scan"),
        (status = 409, description = "Scan running or refusal out of date")
    )
)]
pub(crate) async fn confirm_removal(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    body: Bytes,
) -> Result<Response, ApiError> {
    confirm(&state, admin.user_id, Root::Music, body).await
}

/// As for music, but only the audiobook guard accepts this approval.
#[utoipa::path(
    post,
    path = "/api/admin/audiobooks/confirm-removal",
    operation_id = "admin_confirm_audiobook_removal",
    tag = "admin",
    request_body = Option<ConfirmRemoval>,
    responses(
        (status = 202, description = "The full scan started", body = JobStarted),
        (status = 204, description = "Approved for the next full scan"),
        (status = 404, description = "No audiobook root configured"),
        (status = 409, description = "Scan running or refusal out of date")
    )
)]
pub(crate) async fn confirm_audiobook_removal(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    body: Bytes,
) -> Result<Response, ApiError> {
    if state.audiobooks_dir.is_none() {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no audiobook root",
        ));
    }
    confirm(&state, admin.user_id, Root::Audiobooks, body).await
}

async fn confirm(
    state: &AppState,
    user: i64,
    root: Root,
    body: Bytes,
) -> Result<Response, ApiError> {
    // Older clients send no body. A malformed request must never arm the next scheduled scan.
    if body.is_empty() {
        match root {
            Root::Music => melodico_scanner::confirm_removal(&state.db).await,
            Root::Audiobooks => melodico_scanner::confirm_audiobook_removal(&state.db).await,
        }
        .map_err(internal)?;
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let ConfirmRemoval {
        job_id,
        missing_days,
    } = serde_json::from_slice(&body)
        .map_err(|_| ApiError::new(StatusCode::BAD_REQUEST, "bad_request", "expected a job id"))?;
    let status = job::admin_state(&state.db).await.map_err(internal)?;
    if status.running.is_some() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "job_running",
            "a scan is running",
        ));
    }
    if status.confirmable(root, job_id).is_none()
        || (root == Root::Music && status.missing_days != missing_days)
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "stale_scan",
            "the refusal or recovery period has changed",
        ));
    }
    let params = root.confirmation(job_id, missing_days);
    start_with(&state.jobs, job::KIND, Trigger::User(user), params)
        .await
        .map(IntoResponse::into_response)
}

/// A job just started.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct JobStarted {
    job_id: i64,
}

/// Starts a job of `kind` for the user `user`: 202 with its id, or 409 `job_running` while one
/// runs.
pub(crate) async fn start(
    jobs: &Jobs,
    kind: &str,
    user: i64,
) -> Result<(StatusCode, Json<JobStarted>), ApiError> {
    start_with(jobs, kind, Trigger::User(user), Value::Null).await
}

/// [`start`] by `trigger`, with `params` for the work of the job.
pub(crate) async fn start_with(
    jobs: &Jobs,
    kind: &str,
    trigger: Trigger,
    params: Value,
) -> Result<(StatusCode, Json<JobStarted>), ApiError> {
    match jobs.start_with(kind, trigger, params).await {
        Ok(job_id) => Ok((StatusCode::ACCEPTED, Json(JobStarted { job_id }))),
        Err(StartError::AlreadyRunning(id)) => Err(ApiError::new(
            StatusCode::CONFLICT,
            "job_running",
            format!("job {id} of this kind is running"),
        )),
        Err(e) => Err(internal(format!("cannot start the job {kind}: {e:?}"))),
    }
}

/// A 500: the cause goes to the logs.
pub(crate) fn internal(cause: impl std::fmt::Display) -> ApiError {
    tracing::error!(error = %cause, "admin request failed");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        "Internal Server Error",
    )
}

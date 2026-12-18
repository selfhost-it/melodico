//! What only an admin may do: run a backup, an export or an update of the radio catalog now, see
//! the update running, download the export, confirm the removal of tracks a scan refused.

use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use melodico_core::export;
use melodico_core::jobs::{self, Jobs, StartError, Trigger};
use serde::Serialize;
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

/// `POST /api/admin/library/confirm-removal`: the next scan marks the tracks missing even if the
/// music folder looks unmounted. 204.
#[utoipa::path(
    post,
    path = "/api/admin/library/confirm-removal",
    operation_id = "admin_confirm_removal",
    tag = "admin",
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn confirm_removal(
    _: RequireAdmin,
    State(state): State<AppState>,
) -> Result<StatusCode, ApiError> {
    melodico_scanner::confirm_removal(&state.db)
        .await
        .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Allows the next audiobook scan to apply a confirmed removal.
#[utoipa::path(
    post,
    path = "/api/admin/audiobooks/confirm-removal",
    operation_id = "admin_confirm_audiobook_removal",
    tag = "admin",
    responses(
        (status = 204, description = "Done"),
        (status = 404, description = "No audiobook root configured")
    )
)]
pub(crate) async fn confirm_audiobook_removal(
    _: RequireAdmin,
    State(state): State<AppState>,
) -> Result<StatusCode, ApiError> {
    if state.audiobooks_dir.is_none() {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no audiobook root",
        ));
    }
    melodico_scanner::confirm_audiobook_removal(&state.db)
        .await
        .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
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

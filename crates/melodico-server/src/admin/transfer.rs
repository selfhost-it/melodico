//! A single background job with an administrator-only, durable progress report.
pub(crate) use melodico_scanner::transfer::{
    self, KIND, Saves, TransferStatus, failures, job, latest, saves,
};

use axum::{Json, extract::State, http::StatusCode, response::Response};
use melodico_core::{
    access::{Libraries, Library},
    jobs::{Prepare, StartError, Trigger},
    settings::storage::Category,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{AppState, auth::RequireAdmin, error::ApiError};

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct TransferReport {
    #[schema(required = true)]
    last: Option<TransferStatus>,
}

fn visible(job: &TransferStatus, allowed: Libraries) -> bool {
    job.scope.iter().all(|category| {
        allowed.contains(match category {
            Category::AudiobookCovers | Category::AudiobookMetadata => Library::Audiobooks,
            _ => Library::Music,
        })
    })
}

#[utoipa::path(get,path="/api/admin/library/transfer",operation_id="admin_transfer_status",tag="admin",
responses((status=200,description="Last or current transfer",body=TransferReport)))]
pub(crate) async fn status(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
) -> Result<Response, ApiError> {
    let last = latest(&state.db)
        .await
        .map_err(ApiError::internal)?
        .filter(|job| visible(job, admin.access.libraries));
    Ok(super::health::report(TransferReport { last }))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TransferControl {
    job_id: i64,
    action: TransferAction,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
enum TransferAction {
    Stop,
    Resume,
}

fn changed() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "transfer_changed",
        "Refresh the transfer before trying again",
    )
}

#[utoipa::path(post,path="/api/admin/library/transfer",operation_id="admin_transfer_control",tag="admin",
request_body=TransferControl,responses((status=204,description="Stop requested or transfer resumed"),(status=409,description="Attempt no longer current")))]
pub(crate) async fn control(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Json(input): Json<TransferControl>,
) -> Result<StatusCode, ApiError> {
    let old = input.job_id;
    let job = latest(&state.db)
        .await
        .map_err(ApiError::internal)?
        .filter(|job| job.id == old)
        .ok_or_else(changed)?;
    if !visible(&job, admin.access.libraries) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "forbidden_library",
            "Transfer outside enabled libraries",
        ));
    }
    match input.action {
        TransferAction::Stop => {
            if !state.jobs.cancel_if(KIND, Some(old)).await {
                return Err(changed());
            }
        }
        TransferAction::Resume => {
            let prepare = transfer::resume(old);
            launch(&state, admin.user_id, prepare).await?;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}
pub(super) async fn launch(state: &AppState, user: i64, prepare: Prepare) -> Result<(), ApiError> {
    match state
        .jobs
        .start_prepared(KIND, Trigger::User(user), Value::Null, Some(prepare))
        .await
    {
        Ok(_) => Ok(()),
        Err(StartError::AlreadyRunning(_)) => Err(ApiError::new(
            StatusCode::CONFLICT,
            "job_running",
            "A transfer is already running",
        )),
        Err(StartError::Unknown) => Err(changed()),
        Err(StartError::Db(error)) => Err(ApiError::internal(error)),
    }
}

/// Caller holds the exclusive storage guard, from reading the old settings
/// through this transaction. A refused start saves neither the choices nor the queue.
pub(crate) async fn start(
    state: &AppState,
    user: i64,
    values: Vec<(&'static str, String)>,
    categories: Vec<Category>,
) -> Result<(), ApiError> {
    let prepare = transfer::prepare(
        &state.db,
        state.music_dir.as_deref(),
        &state.data_dir,
        values,
        categories,
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(changed)?;
    launch(state, user, prepare).await
}

//! An administrator can prepare a snapshot and request a graceful restart to install it.

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use melodico_core::backup::restore;
use melodico_core::db::Db;
use melodico_core::jobs::{JobFn, Progress, Trigger};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::admin::{JobStarted, start_with};
use crate::auth::RequireAdmin;
use crate::error::ApiError;

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RestoreRequest {
    /// The file name of a completed server backup.
    file: String,
}

/// Restore a server backup at the next start, after backing up the current database.
#[utoipa::path(
    post,
    path = "/api/admin/restore",
    operation_id = "admin_restore",
    tag = "admin",
    request_body = RestoreRequest,
    responses((status = 202, description = "The job started", body = JobStarted))
)]
pub(crate) async fn start(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Json(request): Json<RestoreRequest>,
) -> Result<(StatusCode, Json<JobStarted>), ApiError> {
    let file = request.file;
    if !restore::valid_name(&file) {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
            "invalid backup name",
        ));
    }
    let backups = state.data_dir.join("backups");
    let file =
        tokio::task::spawn_blocking(move || restore::available(&backups, &file).then_some(file))
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(|| {
                ApiError::new(StatusCode::NOT_FOUND, "not_found", "backup unavailable")
            })?;
    start_with(
        &state.jobs,
        "restore",
        Trigger::User(admin.user_id),
        file.into(),
    )
    .await
}

/// Shared by the restore job and the shutdown path of the server.
#[derive(Clone, Default)]
pub struct Restart {
    requested: Arc<AtomicBool>,
    pub stopping: CancellationToken,
}

impl Restart {
    pub fn exit_code(&self) -> ExitCode {
        if self.requested.load(Ordering::Acquire) {
            tracing::info!("restarting to complete the restore");
            ExitCode::from(75)
        } else {
            ExitCode::SUCCESS
        }
    }

    pub(crate) fn job(self, db: Db, data: &Path) -> JobFn {
        let data = data.to_owned();
        Arc::new(move |job| {
            let (db, data, restart) = (db.clone(), data.clone(), self.clone());
            Box::pin(async move {
                let name = job.params().as_str().ok_or("missing backup name")?;
                restore::prepare(&db, &data, name, &job.token()).await?;
                job.report(Progress {
                    percent: 100,
                    message: Some(name.to_owned()),
                    ..Progress::default()
                });
                restart.requested.store(true, Ordering::Release);
                restart.stopping.cancel();
                Ok(())
            })
        })
    }
}

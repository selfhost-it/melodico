//! An acknowledgement applies to the reported intervals of one album.
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use melodico_core::library::health::HealthQuery;
use melodico_core::library::incomplete::{self, IncompletePage};
use serde::Deserialize;

use crate::AppState;
use crate::auth::RequireAdmin;
use crate::error::ApiError;

#[utoipa::path(
    get, path = "/api/admin/library/health/incomplete", operation_id = "admin_library_incomplete",
    tag = "admin", params(HealthQuery),
    responses((status = 200, description = "Albums with unacknowledged gaps", body = IncompletePage))
)]
pub(crate) async fn page(
    _: RequireAdmin,
    State(state): State<AppState>,
    Query(query): Query<HealthQuery>,
) -> Result<Response, ApiError> {
    Ok(super::health::report(
        incomplete::page(&state.db, &query).await?,
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AcceptGaps {
    signature: String,
}

#[utoipa::path(
    post, path = "/api/admin/library/health/incomplete/{id}/accept", operation_id = "admin_accept_album_gaps",
    tag = "admin", params(("id" = i64, Path)), request_body = AcceptGaps,
    responses((status = 204, description = "Gaps accepted"), (status = 409, description = "Report changed"))
)]
pub(crate) async fn accept(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<AcceptGaps>,
) -> Result<StatusCode, ApiError> {
    if !incomplete::accept(&state.db, id, &input.signature)
        .await
        .map_err(ApiError::internal)?
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "album_gaps_changed",
            "refresh the album report",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

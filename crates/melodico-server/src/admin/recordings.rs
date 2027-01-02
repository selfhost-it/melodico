//! The Music administrator reviews only the disputed tracks of one album.
use super::health::report;
use crate::{AppState, auth::RequireAdmin, error::ApiError};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::Response,
};
use melodico_core::events::Audience;
use melodico_scanner::sync::issues::recordings::{self, RecordingResolution, RecordingReview};
use serde_json::json;

fn stale() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "comparison_changed",
        "Refresh the album before confirming recordings",
    )
}

#[utoipa::path(get, path="/api/admin/library/albums/{id}/recordings", operation_id="admin_recordings_review",
 tag="admin", params(("id"=i64,Path)),
 responses((status=200,description="Review ambiguous recordings",body=RecordingReview),
 (status=409,description="No current recording comparison")))]
pub(crate) async fn review(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let root = state.music_dir.as_deref().ok_or_else(stale)?;
    let comparison: RecordingReview = recordings::review(&state.db, root, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(stale)?;
    Ok(report(comparison))
}

#[utoipa::path(post, path="/api/admin/library/albums/{id}/recordings", operation_id="admin_recordings_resolve",
 tag="admin", params(("id"=i64,Path)), request_body=RecordingResolution,
 responses((status=204,description="Selected decisions saved"),
 (status=202,description="Decisions saved in the database, album write pending"),
 (status=409,description="The comparison or selection is no longer valid")))]
pub(crate) async fn apply(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<RecordingResolution>,
) -> Result<StatusCode, ApiError> {
    let root = state.music_dir.as_deref().ok_or_else(stale)?;
    let complete = recordings::apply(&state.db, root, id, input)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(stale)?;
    state
        .events
        .publish("library.changed", Audience::All, &json!({"albums":[id]}));
    Ok(if complete {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::ACCEPTED
    })
}

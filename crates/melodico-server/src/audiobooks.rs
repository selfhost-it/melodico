//! Catalogue and personal listening state, independent of the music library.

pub(crate) mod authors;
pub(crate) mod bookmarks;
pub(crate) mod download;
pub(crate) mod favorites;
pub(crate) mod media;
pub(crate) mod openlibrary;
pub(crate) mod ratings;

use crate::{AppState, auth::CurrentUser, error::ApiError};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use melodico_core::audiobooks::{
    self, AudiobookDetail, AudiobookPage, AudiobookPosition, AudiobookProgress, AudiobookQuery,
};
use melodico_core::metrics::{
    book_progress::{Operation, Outcome},
    metrics,
};
use std::time::Instant;

/// Filter by listener state, text or exact narrator. For resume use `status=in_progress`, `sort=recent` and `limit=1`.
#[utoipa::path(
    get, path = "/api/audiobooks", operation_id = "audiobooks_list",
    tag = "audiobooks", params(AudiobookQuery),
    responses((status = 200, body = AudiobookPage))
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Query(query): Query<AudiobookQuery>,
) -> Result<Json<AudiobookPage>, ApiError> {
    Ok(Json(
        audiobooks::list(&state.db, viewer.user_id, &query).await?,
    ))
}

/// Files and chapters in playback order, with this listener's progress.
#[utoipa::path(
    get, path = "/api/audiobooks/{id}", operation_id = "audiobooks_detail",
    tag = "audiobooks", params(("id" = i64, Path)),
    responses((status = 200, body = AudiobookDetail))
)]
pub(crate) async fn detail(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<AudiobookDetail>, ApiError> {
    let start = Instant::now();
    let detail = audiobooks::detail(&state.db, viewer.user_id, id).await;
    metrics().book_progress(
        Operation::Read,
        Outcome::from_result(&detail),
        start.elapsed(),
    );
    Ok(Json(detail?))
}

/// The last device where the user chose a point counts, also further back. Save only active
/// playback: every 15 seconds, on pause and on leaving, as `automatic`.
#[utoipa::path(
    put, path = "/api/audiobooks/{id}/progress", operation_id = "audiobooks_progress",
    tag = "audiobooks", params(("id" = i64, Path)), request_body = AudiobookPosition,
    responses(
        (status = 200, body = AudiobookProgress),
        (status = 204, description = "Ignored: an automatic save after a change on another device")
    )
)]
pub(crate) async fn progress(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path(id): Path<i64>,
    Json(position): Json<AudiobookPosition>,
) -> Result<Response, ApiError> {
    let prefs = melodico_core::prefs::load(&state.db, viewer.user_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(crate::auth::unauthorized)?;
    let saved = audiobooks::save(
        &state.db,
        viewer.user_id,
        id,
        &position,
        prefs.book_auto_finish,
    )
    .await?;
    Ok(saved.map_or_else(
        || StatusCode::NO_CONTENT.into_response(),
        |progress| Json(progress).into_response(),
    ))
}

/// Clear the saved position without removing bookmarks.
#[utoipa::path(
    delete, path = "/api/audiobooks/{id}/progress", operation_id = "audiobooks_clear_progress",
    tag = "audiobooks", params(("id" = i64, Path)),
    responses((status = 204, description = "Progress cleared"))
)]
pub(crate) async fn clear(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let start = Instant::now();
    let result = audiobooks::clear(&state.db, viewer.user_id, id).await;
    metrics().book_progress(
        Operation::Reset,
        Outcome::from_result(&result),
        start.elapsed(),
    );
    result?;
    Ok(StatusCode::NO_CONTENT)
}

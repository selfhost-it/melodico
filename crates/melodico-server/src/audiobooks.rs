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
};
use melodico_core::audiobooks::{
    self, AudiobookDetail, AudiobookPage, AudiobookProgress, AudiobookQuery,
};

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
    Ok(Json(
        audiobooks::detail(&state.db, viewer.user_id, id).await?,
    ))
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
pub(crate) struct AudiobookPosition {
    /// Absolute book position. The end always finishes the book. Automatic completion also applies
    /// to positive positions with less than two minutes left in books longer than two minutes.
    position_ms: i64,
    /// Optional per-page ordering for concurrent or retried requests.
    order: Option<audiobooks::PlaybackOrder>,
}

/// Last write wins. Save only active playback, every 15 seconds, on pause and on leaving.
#[utoipa::path(
    put, path = "/api/audiobooks/{id}/progress", operation_id = "audiobooks_progress",
    tag = "audiobooks", params(("id" = i64, Path)), request_body = AudiobookPosition,
    responses((status = 200, body = AudiobookProgress))
)]
pub(crate) async fn progress(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path(id): Path<i64>,
    Json(position): Json<AudiobookPosition>,
) -> Result<Json<AudiobookProgress>, ApiError> {
    let prefs = melodico_core::prefs::load(&state.db, viewer.user_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(crate::auth::unauthorized)?;
    Ok(Json(
        audiobooks::save(
            &state.db,
            viewer.user_id,
            id,
            position.position_ms,
            prefs.book_auto_finish,
            position.order,
        )
        .await?,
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
) -> Result<axum::http::StatusCode, ApiError> {
    audiobooks::clear(&state.db, viewer.user_id, id).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

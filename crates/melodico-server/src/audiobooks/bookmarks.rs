//! The listener's annotated positions in a book.

use crate::{AppState, auth::CurrentUser, error::ApiError};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use melodico_core::audiobooks::bookmarks::{self, AudiobookBookmark, RecentAudiobookBookmark};
use melodico_core::metrics::{bookmarks::Operation, delivery::Api, metrics};
use serde::Deserialize;

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct NewAudiobookBookmark {
    position_ms: i64,
    note: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AudiobookNote {
    /// Use null to clear a note.
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    note: Option<String>,
}

/// The listener's six newest bookmarks across available audiobooks, newest first.
#[utoipa::path(
    get, path = "/api/audiobooks/bookmarks", operation_id = "audiobooks_recent_bookmarks",
    tag = "audiobooks", responses((status = 200, body = Vec<RecentAudiobookBookmark>))
)]
pub(crate) async fn recent(
    State(state): State<AppState>,
    viewer: CurrentUser,
) -> Result<Json<Vec<RecentAudiobookBookmark>>, ApiError> {
    Ok(Json(
        metrics()
            .observe_bookmark(
                Api::Rest,
                Operation::Read,
                bookmarks::recent(&state.db, viewer.user_id),
            )
            .await?,
    ))
}

/// Personal bookmarks in playback order.
#[utoipa::path(
    get, path = "/api/audiobooks/{id}/bookmarks", operation_id = "audiobooks_bookmarks",
    tag = "audiobooks", params(("id" = i64, Path)),
    responses((status = 200, body = Vec<AudiobookBookmark>))
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<Vec<AudiobookBookmark>>, ApiError> {
    Ok(Json(
        metrics()
            .observe_bookmark(
                Api::Rest,
                Operation::Read,
                bookmarks::list(&state.db, viewer.user_id, id),
            )
            .await?,
    ))
}

/// Bookmark a book position without changing progress.
#[utoipa::path(
    post, path = "/api/audiobooks/{id}/bookmarks", operation_id = "audiobooks_bookmark_create",
    tag = "audiobooks", params(("id" = i64, Path)), request_body = NewAudiobookBookmark,
    responses((status = 201, body = AudiobookBookmark))
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path(id): Path<i64>,
    Json(input): Json<NewAudiobookBookmark>,
) -> Result<(StatusCode, Json<AudiobookBookmark>), ApiError> {
    let saved = metrics()
        .observe_bookmark(
            Api::Rest,
            Operation::Create,
            bookmarks::create(
                &state.db,
                viewer.user_id,
                id,
                input.position_ms,
                input.note.as_deref(),
            ),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

/// Replace or clear only the note.
#[utoipa::path(
    patch, path = "/api/audiobooks/{id}/bookmarks/{bookmark_id}", operation_id = "audiobooks_bookmark_edit",
    tag = "audiobooks", params(("id" = i64, Path), ("bookmark_id" = i64, Path)), request_body = AudiobookNote,
    responses((status = 200, body = AudiobookBookmark))
)]
pub(crate) async fn edit(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path((id, bookmark)): Path<(i64, i64)>,
    Json(input): Json<AudiobookNote>,
) -> Result<Json<AudiobookBookmark>, ApiError> {
    Ok(Json(
        metrics()
            .observe_bookmark(
                Api::Rest,
                Operation::Update,
                bookmarks::edit(
                    &state.db,
                    viewer.user_id,
                    id,
                    bookmark,
                    input.note.as_deref(),
                ),
            )
            .await?,
    ))
}

/// Remove one of the listener's bookmarks.
#[utoipa::path(
    delete, path = "/api/audiobooks/{id}/bookmarks/{bookmark_id}", operation_id = "audiobooks_bookmark_delete",
    tag = "audiobooks", params(("id" = i64, Path), ("bookmark_id" = i64, Path)),
    responses((status = 204, description = "Removed"))
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path((id, bookmark)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    metrics()
        .observe_bookmark(
            Api::Rest,
            Operation::Delete,
            bookmarks::delete(&state.db, viewer.user_id, id, bookmark),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

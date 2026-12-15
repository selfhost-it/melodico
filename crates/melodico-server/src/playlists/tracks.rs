//! The tracks of a playlist: add, remove and move them, by position.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::playlists;
use serde::Deserialize;

use super::changed;
use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// Tracks to add, in that order: at `position`, or at the end.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = PlaylistAdd)]
#[serde(deny_unknown_fields)]
pub(crate) struct Add {
    tracks: Vec<i64>,
    position: Option<i64>,
}

/// A move from one position to another.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = PlaylistMove)]
#[serde(deny_unknown_fields)]
pub(crate) struct Move {
    from: i64,
    to: i64,
}

/// `POST /api/playlists/{id}/tracks`: `{"tracks": [ids], "position"?}` adds tracks.
#[utoipa::path(
    post,
    path = "/api/playlists/{id}/tracks",
    operation_id = "playlists_add",
    tag = "playlists",
    params(("id" = i64, Path)),
    request_body = Add,
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn add(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(add): Json<Add>,
) -> Result<StatusCode, ApiError> {
    let change = playlists::add(&state.db, user.user_id, id, &add.tracks, add.position).await?;
    state.collages.schedule(id);
    changed(&state, &user, change);
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/playlists/{id}/tracks/{position}`: takes out the track at a position.
#[utoipa::path(
    delete,
    path = "/api/playlists/{id}/tracks/{position}",
    operation_id = "playlists_remove",
    tag = "playlists",
    params(("id" = i64, Path), ("position" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn remove(
    user: CurrentUser,
    State(state): State<AppState>,
    Path((id, position)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    let change = playlists::remove(&state.db, user.user_id, id, position).await?;
    state.collages.schedule(id);
    changed(&state, &user, change);
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/playlists/{id}/move`: `{"from", "to"}` moves a track: "Sposta in cima", "Sposta
/// su", "Sposta giù" or anywhere.
#[utoipa::path(
    post,
    path = "/api/playlists/{id}/move",
    operation_id = "playlists_move",
    tag = "playlists",
    params(("id" = i64, Path)),
    request_body = Move,
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn move_to(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(order): Json<Move>,
) -> Result<StatusCode, ApiError> {
    let change = playlists::move_to(&state.db, user.user_id, id, order.from, order.to).await?;
    state.collages.schedule(id);
    changed(&state, &user, change);
    Ok(StatusCode::NO_CONTENT)
}

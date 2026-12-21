use axum::{
    extract::{Path, State},
    http::StatusCode,
};
use melodico_core::audiobooks::favorites;
use serde_json::json;

use crate::{AppState, auth::CurrentUser, error::ApiError, library::user_data::changed};

async fn set(
    state: &AppState,
    user: &CurrentUser,
    id: i64,
    on: bool,
) -> Result<StatusCode, ApiError> {
    favorites::set(&state.db, user.user_id, id, on).await?;
    changed(
        state,
        user,
        &json!({"kind":"audiobook","id":id,"favorite":on}),
    );
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put, path = "/api/audiobooks/{id}/favorite", operation_id = "audiobooks_favorite_add",
    tag = "audiobooks", params(("id" = i64, Path)),
    responses((status = 204, description = "Favorite added"))
)]
pub(crate) async fn add(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    set(&state, &user, id, true).await
}

#[utoipa::path(
    delete, path = "/api/audiobooks/{id}/favorite", operation_id = "audiobooks_favorite_remove",
    tag = "audiobooks", params(("id" = i64, Path)),
    responses((status = 204, description = "Favorite removed"))
)]
pub(crate) async fn remove(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    set(&state, &user, id, false).await
}

//! `GET`, `PUT` and `POST /api/me/queue`: the play queue of the signed-in user. `POST` is
//! `PUT` for `navigator.sendBeacon`, which the web player uses when the page closes. See
//! docs/streaming.md, "Queue".

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use melodico_core::queue::{self, NewQueue, SavedQueue};

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::library::plays::WEB_CLIENT;

/// `GET /api/me/queue`: the saved queue, empty if never saved.
#[utoipa::path(
    get,
    path = "/api/me/queue",
    operation_id = "queue_get",
    tag = "me",
    responses((status = 200, description = "OK", body = SavedQueue))
)]
pub(crate) async fn get(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<SavedQueue>, ApiError> {
    Ok(Json(queue::load(&state.db, user.user_id).await?))
}

/// `PUT /api/me/queue`: replaces the saved queue, unless the save is `automatic` and another device
/// changed the queue last. A `current_index` outside the tracks, or a negative position, is a 422
/// `invalid_request`.
#[utoipa::path(
    put,
    path = "/api/me/queue",
    operation_id = "queue_put",
    tag = "me",
    request_body = NewQueue,
    responses((status = 204, description = "Saved, or ignored"))
)]
pub(crate) async fn put(
    user: CurrentUser,
    State(state): State<AppState>,
    Json(new): Json<NewQueue>,
) -> Result<StatusCode, ApiError> {
    queue::save(&state.db, user.user_id, &new, WEB_CLIENT).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/me/queue`: as `PUT`, for `navigator.sendBeacon` when the page closes.
#[utoipa::path(
    post,
    path = "/api/me/queue",
    operation_id = "queue_beacon",
    tag = "me",
    request_body = NewQueue,
    responses((status = 204, description = "Saved, or ignored"))
)]
pub(crate) async fn beacon(
    user: CurrentUser,
    state: State<AppState>,
    new: Json<NewQueue>,
) -> Result<StatusCode, ApiError> {
    put(user, state, new).await
}

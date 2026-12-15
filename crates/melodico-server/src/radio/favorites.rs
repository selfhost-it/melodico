//! The favorite stations of the user, in the user's order, and the history.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::radio::history::{self, Listen};
use melodico_core::radio::{Summary, favorites};
use serde::Deserialize;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The starts the history lists.
const HISTORY: i64 = 50;

#[derive(Deserialize, utoipa::ToSchema)]
#[schema(as = FavoriteOrder)]
#[serde(deny_unknown_fields)]
pub(crate) struct Order {
    stations: Vec<String>,
}

/// `GET /api/radio/favorites`: the favorites the user can see, in the user's order.
#[utoipa::path(
    get,
    path = "/api/radio/favorites",
    operation_id = "radio_favorites_list",
    tag = "radio",
    responses((status = 200, description = "OK", body = Vec<Summary>))
)]
pub(crate) async fn list(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<Vec<Summary>>, ApiError> {
    let list = favorites::list(&state.db, user.user_id).await;
    Ok(Json(list.map_err(ApiError::internal)?))
}

/// `PUT /api/radio/favorites/{id}`: adds a station at the end of the favorites; one already there
/// stays where it is.
#[utoipa::path(
    put,
    path = "/api/radio/favorites/{id}",
    operation_id = "radio_favorites_add",
    tag = "radio",
    params(("id" = String, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn add(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let added = favorites::add(&state.db, user.user_id, &id).await;
    if !added.map_err(ApiError::internal)? {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such station",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/radio/favorites/{id}`: takes a station out of the favorites.
#[utoipa::path(
    delete,
    path = "/api/radio/favorites/{id}",
    operation_id = "radio_favorites_remove",
    tag = "radio",
    params(("id" = String, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn remove(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let removed = favorites::remove(&state.db, user.user_id, &id).await;
    removed.map_err(ApiError::internal)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/radio/favorites`: `{"stations": [ids]}` puts those favorites first, in that order;
/// the others follow in their order.
#[utoipa::path(
    put,
    path = "/api/radio/favorites",
    operation_id = "radio_favorites_reorder",
    tag = "radio",
    request_body = Order,
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn reorder(
    user: CurrentUser,
    State(state): State<AppState>,
    Json(order): Json<Order>,
) -> Result<StatusCode, ApiError> {
    let done = favorites::reorder(&state.db, user.user_id, &order.stations).await;
    if !done.map_err(ApiError::internal)? {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
            "give each favorite at most once, and only favorites",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/radio/history`: the last starts of the user, the latest first.
#[utoipa::path(
    get,
    path = "/api/radio/history",
    operation_id = "radio_favorites_recent",
    tag = "radio",
    responses((status = 200, description = "OK", body = Vec<Listen>))
)]
pub(crate) async fn recent(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<Vec<Listen>>, ApiError> {
    let list = history::recent(&state.db, user.user_id, HISTORY).await;
    Ok(Json(list.map_err(ApiError::internal)?))
}

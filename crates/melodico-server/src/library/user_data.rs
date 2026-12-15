//! Ratings, favorites and disabled tracks. Each change is sent to the other open views
//! of the same user as the event `userdata.changed`.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::events::Audience;
use melodico_core::library::user_data::{self, Kind};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The body of a rating: 1 to 5, or null to remove it.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub(crate) struct Rating {
    #[serde(default)]
    rating: Option<u8>,
}

/// Tells the open views of `user` what changed: Subsonic sends the same.
pub(crate) fn changed(state: &AppState, user: &CurrentUser, data: &Value) {
    let audience = Audience::User(user.user_id);
    state.events.publish("userdata.changed", audience, data);
}

/// `PUT /api/ratings/{kind}/{id}`: `{"rating": 1..5 | null}`.
#[utoipa::path(
    put,
    path = "/api/ratings/{kind}/{id}",
    operation_id = "user_data_rate",
    tag = "library",
    params(("kind" = Kind, Path), ("id" = i64, Path)),
    request_body = Rating,
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn rate(
    user: CurrentUser,
    State(state): State<AppState>,
    Path((kind, id)): Path<(Kind, i64)>,
    Json(body): Json<Rating>,
) -> Result<StatusCode, ApiError> {
    user_data::rate(&state.db, user.user_id, kind, id, body.rating).await?;
    let data = json!({ "kind": kind, "id": id, "rating": body.rating });
    changed(&state, &user, &data);
    Ok(StatusCode::NO_CONTENT)
}

async fn favorite(
    state: &AppState,
    user: &CurrentUser,
    (kind, id): (Kind, i64),
    on: bool,
) -> Result<StatusCode, ApiError> {
    user_data::favor(&state.db, user.user_id, kind, id, on).await?;
    changed(
        state,
        user,
        &json!({ "kind": kind, "id": id, "favorite": on }),
    );
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/favorites/{kind}/{id}`: a favorite of the user.
#[utoipa::path(
    put,
    path = "/api/favorites/{kind}/{id}",
    operation_id = "user_data_favor",
    tag = "library",
    params(("kind" = Kind, Path), ("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn favor(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(target): Path<(Kind, i64)>,
) -> Result<StatusCode, ApiError> {
    favorite(&state, &user, target, true).await
}

/// `DELETE /api/favorites/{kind}/{id}`: no longer a favorite.
#[utoipa::path(
    delete,
    path = "/api/favorites/{kind}/{id}",
    operation_id = "user_data_unfavor",
    tag = "library",
    params(("kind" = Kind, Path), ("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn unfavor(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(target): Path<(Kind, i64)>,
) -> Result<StatusCode, ApiError> {
    favorite(&state, &user, target, false).await
}

async fn disabled(
    state: &AppState,
    user: &CurrentUser,
    id: i64,
    on: bool,
) -> Result<StatusCode, ApiError> {
    user_data::disable(&state.db, user.user_id, id, on).await?;
    changed(
        state,
        user,
        &json!({ "kind": "track", "id": id, "disabled": on }),
    );
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/disabled-tracks/{id}`: the track is not played for the user.
#[utoipa::path(
    put,
    path = "/api/disabled-tracks/{id}",
    operation_id = "user_data_disable",
    tag = "library",
    params(("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn disable(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    disabled(&state, &user, id, true).await
}

/// `DELETE /api/disabled-tracks/{id}`: the track plays again for the user.
#[utoipa::path(
    delete,
    path = "/api/disabled-tracks/{id}",
    operation_id = "user_data_enable",
    tag = "library",
    params(("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn enable(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    disabled(&state, &user, id, false).await
}

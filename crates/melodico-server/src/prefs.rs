//! `GET` and `PUT /api/me/prefs`: the preferences of the interface of the signed-in user. See
//! docs/auth.md, "Profile and preferences".

use axum::Json;
use axum::extract::State;
use melodico_core::prefs::{self, Prefs};

use crate::AppState;
use crate::auth::{CurrentUser, unauthorized};
use crate::error::ApiError;

/// `GET /api/me/prefs`: every preference, the defaults for those never set.
#[utoipa::path(
    get,
    path = "/api/me/prefs",
    operation_id = "prefs_get",
    tag = "me",
    responses((status = 200, description = "OK", body = Prefs))
)]
pub(crate) async fn get(
    viewer: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<Prefs>, ApiError> {
    prefs::load(&state.db, viewer.user_id)
        .await
        .map_err(ApiError::internal)?
        .map(Json)
        .ok_or_else(unauthorized)
}

/// `PUT /api/me/prefs`: replaces the preferences; a key left out takes its default. An unknown key
/// or value is a 422 `invalid_request` of the JSON extractor.
#[utoipa::path(
    put,
    path = "/api/me/prefs",
    operation_id = "prefs_put",
    tag = "me",
    request_body = Prefs,
    responses((status = 200, description = "OK", body = Prefs))
)]
pub(crate) async fn put(
    viewer: CurrentUser,
    State(state): State<AppState>,
    Json(new): Json<Prefs>,
) -> Result<Json<Prefs>, ApiError> {
    let saved = prefs::save(&state.db, viewer.user_id, &new)
        .await
        .map_err(ApiError::internal)?;
    if !saved {
        return Err(unauthorized());
    }
    Ok(Json(new))
}

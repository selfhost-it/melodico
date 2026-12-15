//! `/api/me/app-keys`: the keys of the Subsonic apps of the signed-in user, one per device. A key is
//! shown once, when it is created; the list shows only its last characters. See docs/auth.md,
//! "Keys for the apps".

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::app_keys::{self, AppKey};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::session::now;

/// The longest name of a key, in characters.
const NAME_LIMIT: usize = 100;

/// The body of a new key.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewKey {
    /// The device, as "Substreamer · telefono".
    name: String,
}

/// A key as the list shows it, without the key itself.
#[derive(Serialize, utoipa::ToSchema)]
#[schema(as = AppKey)]
pub(crate) struct KeyView {
    id: i64,
    /// The device, as "Substreamer · telefono".
    name: String,
    /// The last characters of the key; null when `reenter`.
    hint: Option<String>,
    /// Another master key encrypted it, so it no longer works and must be created again.
    reenter: bool,
    created_at: i64,
    last_used_at: Option<i64>,
    last_ip: Option<String>,
    /// The parameter `c` of the app at its last use.
    client: Option<String>,
}

/// A new key, with the key itself.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct NewAppKey {
    id: i64,
    name: String,
    key: String,
    created_at: i64,
}

/// `GET /api/me/app-keys`: the keys not revoked, the newest first, without the keys themselves.
#[utoipa::path(
    get,
    path = "/api/me/app-keys",
    operation_id = "app_keys_list",
    tag = "me",
    responses((status = 200, description = "OK", body = Vec<KeyView>))
)]
pub(crate) async fn list(
    viewer: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<Vec<KeyView>>, ApiError> {
    let keys = app_keys::list(&state.db, &state.master_key, viewer.user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(keys.iter().map(describe).collect()))
}

/// `POST /api/me/app-keys` `{name}`: 201 with a new key, which no later answer shows again; 422
/// `invalid_request` for a name not valid.
#[utoipa::path(
    post,
    path = "/api/me/app-keys",
    operation_id = "app_keys_create",
    tag = "me",
    request_body = NewKey,
    responses((status = 201, description = "The key, shown this once", body = NewAppKey))
)]
pub(crate) async fn create(
    viewer: CurrentUser,
    State(state): State<AppState>,
    Json(new): Json<NewKey>,
) -> Result<(StatusCode, Json<NewAppKey>), ApiError> {
    let name = new.name.trim();
    let length = name.chars().count();
    if length == 0 || length > NAME_LIMIT || name.chars().any(char::is_control) {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
            "the name needs 1 to 100 characters",
        ));
    }
    let now = now();
    let (id, key) = app_keys::create(&state.db, &state.master_key, viewer.user_id, name, now)
        .await
        .map_err(ApiError::internal)?;
    tracing::info!(user = viewer.user_id, key = id, "app key created");
    let created = NewAppKey {
        id,
        name: name.to_owned(),
        key: key.as_str().to_owned(),
        created_at: now,
    };
    Ok((StatusCode::CREATED, Json(created)))
}

/// `DELETE /api/me/app-keys/{id}`: 204, and the app of the key is refused from its next request;
/// 404 for a key of anyone else or already revoked.
#[utoipa::path(
    delete,
    path = "/api/me/app-keys/{id}",
    operation_id = "app_keys_revoke",
    tag = "me",
    params(("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn revoke(
    viewer: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let revoked = app_keys::revoke(&state.db, viewer.user_id, id, now())
        .await
        .map_err(ApiError::internal)?;
    if !revoked {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such key",
        ));
    }
    tracing::info!(user = viewer.user_id, key = id, "app key revoked");
    Ok(StatusCode::NO_CONTENT)
}

fn describe(key: &AppKey) -> KeyView {
    KeyView {
        id: key.id,
        name: key.name.clone(),
        hint: key.hint.clone(),
        reenter: key.hint.is_none(),
        created_at: key.created_at,
        last_used_at: key.last_used_at,
        last_ip: key.last_ip.clone(),
        client: key.last_client.clone(),
    }
}

//! The sessions of a user, as devices: `/api/me/sessions` for the user, `/api/admin/users/{id}` for
//! an admin. The keys of the Subsonic apps join the list; the user revokes them through
//! `/api/me/app-keys`, an admin through `/api/admin/users/{id}/app-keys`. See docs/auth.md.

use std::cmp::Reverse;
use std::net::IpAddr;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use melodico_core::app_keys::{self, AppKey};
use melodico_core::sessions::{self, Device};
use melodico_core::users;
use serde::Serialize;

use crate::AppState;
use crate::auth::{CurrentUser, RequireAdmin};
use crate::client::Place;
use crate::error::ApiError;
use crate::session::{Session, clear_cookie, now};

/// A device of a user: a session, or the key of an app (`kind`).
#[derive(Serialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum DeviceView {
    Session {
        id: String,
        /// The label of the client, else the browser and system of its `User-Agent`.
        device: Option<String>,
        mobile: bool,
        ip: Option<String>,
        place: Option<Place>,
        /// `password` or `oidc`.
        auth_method: String,
        created_at: i64,
        last_seen_at: i64,
        /// The session of the request.
        current: bool,
    },
    AppKey {
        id: i64,
        /// The name of the key.
        device: String,
        /// The parameter `c` of the app at its last use.
        client: Option<String>,
        mobile: bool,
        ip: Option<String>,
        place: Option<Place>,
        /// `app_key`.
        auth_method: String,
        created_at: i64,
        /// Null if the key was never used.
        last_seen_at: Option<i64>,
        current: bool,
    },
}

/// How many sessions ended.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct Revoked {
    pub(crate) revoked: u64,
}

/// `GET /api/me/sessions`: the devices of the signed-in user, the latest used first.
#[utoipa::path(
    get,
    path = "/api/me/sessions",
    operation_id = "devices_mine",
    tag = "me",
    responses((status = 200, description = "OK", body = Vec<DeviceView>))
)]
pub(crate) async fn mine(
    viewer: CurrentUser,
    Extension(session): Extension<Session>,
    State(state): State<AppState>,
) -> Result<Json<Vec<DeviceView>>, ApiError> {
    list(&state, viewer.user_id, &session.id).await
}

/// `DELETE /api/me/sessions/{id}`: ends a session of the signed-in user; 404 for any other.
#[utoipa::path(
    delete,
    path = "/api/me/sessions/{id}",
    operation_id = "devices_end",
    tag = "me",
    params(("id" = String, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn end(
    viewer: CurrentUser,
    Extension(session): Extension<Session>,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let ended = sessions::revoke(&state.db, viewer.user_id, &id)
        .await
        .map_err(ApiError::internal)?;
    if !ended {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such session",
        ));
    }
    state.signouts.sign_out(viewer.user_id);
    tracing::info!(user = viewer.user_id, "session ended by its user");
    if id == session.id {
        let cookie = clear_cookie(state.site.secure_context());
        return Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)]).into_response());
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `POST /api/me/sessions/revoke-others`: ends every session of the signed-in user but this one.
#[utoipa::path(
    post,
    path = "/api/me/sessions/revoke-others",
    operation_id = "devices_end_others",
    tag = "me",
    responses((status = 200, description = "OK", body = Revoked))
)]
pub(crate) async fn end_others(
    viewer: CurrentUser,
    Extension(session): Extension<Session>,
    State(state): State<AppState>,
) -> Result<Json<Revoked>, ApiError> {
    let ended = sessions::revoke_others(&state.db, viewer.user_id, &session.id)
        .await
        .map_err(ApiError::internal)?;
    state.signouts.sign_out(viewer.user_id);
    tracing::info!(
        user = viewer.user_id,
        ended,
        "other sessions ended by their user"
    );
    Ok(Json(Revoked { revoked: ended }))
}

/// `GET /api/admin/users/{id}/sessions`: the devices of the user `id`.
#[utoipa::path(
    get,
    path = "/api/admin/users/{id}/sessions",
    operation_id = "devices_of_user",
    tag = "admin",
    params(("id" = i64, Path)),
    responses((status = 200, description = "OK", body = Vec<DeviceView>))
)]
pub(crate) async fn of_user(
    _: RequireAdmin,
    Extension(session): Extension<Session>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Vec<DeviceView>>, ApiError> {
    exists(&state, id).await?;
    list(&state, id, &session.id).await
}

/// `POST /api/admin/users/{id}/logout-all`: ends every session of the user `id` at once.
#[utoipa::path(
    post,
    path = "/api/admin/users/{id}/logout-all",
    operation_id = "devices_logout_all",
    tag = "admin",
    params(("id" = i64, Path)),
    responses((status = 200, description = "OK", body = Revoked))
)]
pub(crate) async fn logout_all(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Revoked>, ApiError> {
    exists(&state, id).await?;
    let ended = sessions::revoke_all(&state.db, id)
        .await
        .map_err(ApiError::internal)?;
    state.signouts.sign_out(id);
    tracing::info!(
        user = id,
        admin = admin.user_id,
        ended,
        "every session ended by an admin"
    );
    Ok(Json(Revoked { revoked: ended }))
}

/// `DELETE /api/admin/users/{id}/sessions/{session}`: ends one session of the user `id`; 404 for an
/// unknown user or a session that is not theirs.
#[utoipa::path(
    delete,
    path = "/api/admin/users/{id}/sessions/{session}",
    operation_id = "devices_end_of_user",
    tag = "admin",
    params(("id" = i64, Path), ("session" = String, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn end_of_user(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path((id, session)): Path<(i64, String)>,
) -> Result<StatusCode, ApiError> {
    let ended = sessions::revoke(&state.db, id, &session)
        .await
        .map_err(ApiError::internal)?;
    if !ended {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such session",
        ));
    }
    state.signouts.sign_out(id);
    tracing::info!(
        user = id,
        admin = admin.user_id,
        "session ended by an admin"
    );
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/admin/users/{id}/app-keys/{key}`: revokes one app key of the user `id`; 404 for an
/// unknown user or a key that is not theirs or is already revoked.
#[utoipa::path(
    delete,
    path = "/api/admin/users/{id}/app-keys/{key}",
    operation_id = "devices_revoke_key_of_user",
    tag = "admin",
    params(("id" = i64, Path), ("key" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn revoke_key_of_user(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path((id, key)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    let revoked = app_keys::revoke(&state.db, id, key, now())
        .await
        .map_err(ApiError::internal)?;
    if !revoked {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such key",
        ));
    }
    tracing::info!(
        user = id,
        admin = admin.user_id,
        key,
        "app key revoked by an admin"
    );
    Ok(StatusCode::NO_CONTENT)
}

/// 404 `not_found` unless the user `id` exists.
async fn exists(state: &AppState, id: i64) -> Result<(), ApiError> {
    users::by_id(&state.db, id)
        .await
        .map_err(ApiError::internal)?
        .map(|_| ())
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such user"))
}

/// The devices of `user_id`, the latest used first: its sessions, `current` the one of the request,
/// and its app keys.
async fn list(
    state: &AppState,
    user_id: i64,
    current: &str,
) -> Result<Json<Vec<DeviceView>>, ApiError> {
    let sessions = sessions::list(&state.db, user_id, now())
        .await
        .map_err(ApiError::internal)?;
    let keys = app_keys::list(&state.db, &state.master_key, user_id)
        .await
        .map_err(ApiError::internal)?;
    let mut devices: Vec<(i64, DeviceView)> = sessions
        .iter()
        .map(|device| (device.last_seen_at, describe(device, current, state)))
        .collect();
    devices.extend(keys.iter().map(|key| {
        let used = key.last_used_at.unwrap_or(key.created_at);
        (used, describe_key(key, state))
    }));
    devices.sort_by_key(|(used, _)| Reverse(*used));
    Ok(Json(
        devices.into_iter().map(|(_, device)| device).collect(),
    ))
}

/// A session as the list shows it.
fn describe(device: &Device, current: &str, state: &AppState) -> DeviceView {
    let (name, mobile) = device_name(device.user_agent.as_deref().unwrap_or_default());
    DeviceView::Session {
        id: device.id.clone(),
        device: device.client_label.clone().or(name),
        mobile,
        ip: device.ip.clone(),
        place: place(device.ip.as_deref(), state),
        auth_method: device.auth_method.clone(),
        created_at: device.created_at,
        last_seen_at: device.last_seen_at,
        current: device.id == current,
    }
}

/// A key of an app as the list shows it: its name, the app (`client`) and its last use, null if it
/// was never used.
fn describe_key(key: &AppKey, state: &AppState) -> DeviceView {
    DeviceView::AppKey {
        id: key.id,
        device: key.name.clone(),
        client: key.last_client.clone(),
        mobile: false,
        ip: key.last_ip.clone(),
        place: place(key.last_ip.as_deref(), state),
        auth_method: "app_key".to_owned(),
        created_at: key.created_at,
        last_seen_at: key.last_used_at,
        current: false,
    }
}

/// Where the address `ip` is; None without an address.
fn place(ip: Option<&str>, state: &AppState) -> Option<Place> {
    let ip = ip?.parse::<IpAddr>().ok()?;
    Some(Place::of(ip, &state.site.home_networks))
}

/// The browser and system of a `User-Agent`, as "Firefox · Linux", and whether it is a phone or a
/// tablet. None when neither is known.
pub(crate) fn device_name(agent: &str) -> (Option<String>, bool) {
    let has = |part: &str| agent.contains(part);
    // Order matters: Edge and Opera say Chrome, Chrome says Safari.
    let browser = [
        ("Edg/", "Edge"),
        ("OPR/", "Opera"),
        ("Firefox/", "Firefox"),
        ("FxiOS/", "Firefox"),
        ("CriOS/", "Chrome"),
        ("Chromium/", "Chromium"),
        ("Chrome/", "Chrome"),
        ("Safari/", "Safari"),
    ]
    .into_iter()
    .find_map(|(part, name)| has(part).then_some(name));
    // iPhone and iPad say "like Mac OS X", Android says Linux.
    let system = [
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android"),
        ("Windows", "Windows"),
        ("CrOS", "ChromeOS"),
        ("Mac OS X", "macOS"),
        ("Linux", "Linux"),
    ]
    .into_iter()
    .find_map(|(part, name)| has(part).then_some(name));
    let mobile = matches!(system, Some("iPhone" | "iPad" | "Android")) || has("Mobile");
    let name = match (browser, system) {
        (Some(browser), Some(system)) => Some(format!("{browser} · {system}")),
        (one, other) => one.or(other).map(str::to_owned),
    };
    (name, mobile)
}

#[cfg(test)]
mod tests;

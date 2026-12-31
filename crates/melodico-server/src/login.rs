//! `POST /api/auth/login`, `POST /api/auth/logout` and `GET /api/auth/me`. See docs/auth.md.

use std::net::IpAddr;

use axum::extract::State;
use axum::http::header::{SET_COOKIE, USER_AGENT};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use melodico_core::access::{Library, Permission, Quality, Role};
use melodico_core::metrics::{AuthChannel, AuthResult, metrics};
use melodico_core::password::{self, Verified};
use melodico_core::sessions::{self, NewSession};
use melodico_core::users;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::{CurrentUser, unauthorized};
use crate::client::ClientIp;
use crate::error::ApiError;
use crate::session::{Session, clear_cookie, now, set_cookie};

/// The longest `User-Agent` kept with a session.
const USER_AGENT_LIMIT: usize = 512;

/// The body of a sign-in.
#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct Login {
    username: String,
    password: String,
    /// "Remember this device".
    #[serde(default)]
    remember: bool,
}

/// `POST /api/auth/login`: a new session and its cookie, with the profile of the user. An unknown
/// user, a wrong password, a user of OIDC only and a disabled user get the same 401
/// `invalid_credentials`, after the same work. Failures count towards the limits of `crate::limits`:
/// a delay, then 429 `too_many_attempts`.
#[utoipa::path(
    post,
    path = "/api/auth/login",
    operation_id = "login_login",
    tag = "auth",
    request_body = Login,
    responses((status = 200, description = "The profile of the user; the session cookie is set", body = Me))
)]
pub(crate) async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(login): Json<Login>,
) -> Result<Response, ApiError> {
    let response = password_sign_in(state, ip, headers, login).await;
    let result = match &response {
        Ok(response) if response.status() == StatusCode::TOO_MANY_REQUESTS => AuthResult::Limited,
        Ok(_) => AuthResult::Ok,
        Err(error) if error.status == StatusCode::UNAUTHORIZED => AuthResult::Denied,
        Err(_) => AuthResult::Error,
    };
    metrics().authentication(AuthChannel::Web, result);
    response
}

async fn password_sign_in(
    state: AppState,
    ip: IpAddr,
    headers: HeaderMap,
    login: Login,
) -> Result<Response, ApiError> {
    if let Err(refused) = state.limits.admit("sign-in", ip, &login.username).await {
        return Ok(refused);
    }
    let found = users::credentials(&state.db, &login.username)
        .await
        .map_err(ApiError::internal)?;
    // A disabled user is checked against the dummy hash, as an unknown one.
    let (user_id, hash) = match found {
        Some(user) if !user.disabled => (Some(user.user_id), user.password_hash),
        _ => (None, None),
    };
    let verified = password::verify_blocking(login.password.clone(), hash).await;
    // A failure is already counted by `check`.
    let (Verified::Right { rehash }, Some(user_id)) = (verified, user_id) else {
        tracing::warn!(username = ?login.username, client_ip = %ip, "sign-in failed: wrong username or password");
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
            "wrong username or password",
        ));
    };
    state.limits.succeeded(ip, &login.username);
    if rehash {
        let hash = password::hash_blocking(login.password).await;
        if let Err(e) = users::set_password_hash(&state.db, user_id, &hash).await {
            tracing::warn!(error = %e, user = user_id, "cannot store the new password hash");
        }
    }
    open_session(&state, user_id, ip, &headers, login.remember).await
}

/// A new session of the user `user_id`, signed in with a password from `ip`: the response with its
/// cookie and the profile of the user.
pub(crate) async fn open_session(
    state: &AppState,
    user_id: i64,
    ip: IpAddr,
    headers: &HeaderMap,
    remember: bool,
) -> Result<Response, ApiError> {
    let cookie = new_session(state, user_id, ip, headers, remember, "password").await?;
    let profile = profile(state, user_id).await?;
    Ok(([(SET_COOKIE, cookie)], Json(profile)).into_response())
}

/// A new session of the user `user_id`, signed in from `ip` with `auth_method` (`password` or
/// `oidc`): the `Set-Cookie` of its cookie.
pub(crate) async fn new_session(
    state: &AppState,
    user_id: i64,
    ip: IpAddr,
    headers: &HeaderMap,
    remember: bool,
    auth_method: &str,
) -> Result<HeaderValue, ApiError> {
    let (token, id) = sessions::new_token();
    let now = now();
    let ip = ip.to_string();
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|agent| agent.to_str().ok())
        // Visible ASCII: any byte is a character boundary.
        .map(|agent| &agent[..agent.len().min(USER_AGENT_LIMIT)]);
    let session = NewSession {
        user_id,
        remember,
        ip: Some(&ip),
        user_agent,
        client_label: None,
        auth_method,
    };
    sessions::create(&state.db, &id, session, now)
        .await
        .map_err(ApiError::internal)?;
    users::signed_in(&state.db, user_id, now)
        .await
        .map_err(ApiError::internal)?;
    tracing::info!(user = user_id, client_ip = %ip, remember, auth_method, "signed in");
    Ok(set_cookie(&token, remember, state.site.secure_context()))
}

/// `POST /api/auth/logout`: ends the session of the request, if any, and removes its cookie.
#[utoipa::path(
    post,
    path = "/api/auth/logout",
    operation_id = "login_logout",
    tag = "auth",
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn logout(
    State(state): State<AppState>,
    session: Option<Extension<Session>>,
) -> Result<Response, ApiError> {
    if let Some(Extension(session)) = session {
        sessions::revoke(&state.db, session.user_id, &session.id)
            .await
            .map_err(ApiError::internal)?;
        state.signouts.sign_out(session.user_id);
        tracing::info!(user = session.user_id, "signed out");
    }
    let cookie = clear_cookie(state.site.secure_context());
    Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)]).into_response())
}

/// `GET /api/auth/me`: the signed-in user.
#[utoipa::path(
    get,
    path = "/api/auth/me",
    operation_id = "login_me",
    tag = "auth",
    responses((status = 200, description = "OK", body = Me))
)]
pub(crate) async fn me(
    viewer: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<Me>, ApiError> {
    profile(&state, viewer.user_id).await.map(Json)
}

/// The signed-in user, as the app shows it.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct Me {
    /// When the account was created, in seconds since 1970.
    created_at: i64,
    id: i64,
    username: String,
    display_name: String,
    email: Option<String>,
    role: Role,
    /// The permissions of the role with the overrides of the user.
    permissions: Vec<Permission>,
    libraries: Vec<Library>,
    max_quality: Quality,
    /// The identity provider manages the name and the email.
    oidc: bool,
    /// The user can change a password of melodico.
    local_password: bool,
}

/// What the app shows of the user `id`.
pub(crate) async fn profile(state: &AppState, id: i64) -> Result<Me, ApiError> {
    let user = users::by_id(&state.db, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(unauthorized)?;
    let account = users::account(&state.db, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(unauthorized)?;
    Ok(Me {
        created_at: account.created_at,
        id: user.id,
        username: user.username,
        display_name: user.display_name,
        email: user.email,
        role: user.access.role,
        permissions: user.access.permissions.iter().collect(),
        libraries: user.access.libraries.iter().collect(),
        max_quality: user.access.max_quality,
        oidc: account.oidc,
        local_password: account.password_hash.is_some(),
    })
}

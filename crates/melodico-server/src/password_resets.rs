//! Links to choose a new password: an admin creates one for a user with
//! `POST /api/admin/users/{id}/password-reset`; the user sees it and sets the password at
//! `/api/password-reset/{token}`. See docs/auth.md, "New passwords".

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use melodico_core::password;
use melodico_core::password_resets;
use melodico_core::users;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::account::managed_by_oidc;
use crate::auth::RequireAdmin;
use crate::client::ClientIp;
use crate::error::ApiError;
use crate::links::{self, admitted};
use crate::session::now;
use crate::setup::weak_password;

/// What the limits count the uses of these links against.
const KIND: &str = "password link";
/// The path of the page of a link in the app.
const PAGE: &str = "/reset-password";

/// The body of a new password.
#[derive(Deserialize, utoipa::ToSchema)]
#[schema(as = ResetPassword)]
pub(crate) struct NewPassword {
    password: String,
}

/// A new link to choose a password.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ResetLink {
    link: String,
    /// Unix seconds.
    expires_at: i64,
}

/// What the user sees of a link.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ResetInfo {
    username: String,
    /// Unix seconds.
    expires_at: i64,
}

/// `POST /api/admin/users/{id}/password-reset`: a new link for the user `id`, valid for 24 hours,
/// 201 `{link, expires_at}`; the earlier links of the user stop working. 404 for an unknown user,
/// 403 `managed_by_oidc` for a user of OIDC only.
#[utoipa::path(
    post,
    path = "/api/admin/users/{id}/password-reset",
    operation_id = "password_resets_create",
    tag = "admin",
    params(("id" = i64, Path)),
    responses((status = 201, description = "Created", body = ResetLink))
)]
pub(crate) async fn create(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<(StatusCode, Json<ResetLink>), ApiError> {
    let account = users::account(&state.db, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such user"))?;
    if account.oidc && account.password_hash.is_none() {
        return Err(managed_by_oidc());
    }
    let (token, expires_at) = password_resets::create(&state.db, id, now())
        .await
        .map_err(ApiError::internal)?;
    tracing::info!(user = id, admin = admin.user_id, "password link created");
    let created = ResetLink {
        link: links::link(&state, PAGE, &token),
        expires_at,
    };
    Ok((StatusCode::CREATED, Json(created)))
}

/// `GET /api/password-reset/{token}`: the link, if it works: `{username, expires_at}`.
#[utoipa::path(
    get,
    path = "/api/password-reset/{token}",
    operation_id = "password_resets_show",
    tag = "auth",
    params(("token" = String, Path)),
    responses((status = 200, description = "OK", body = ResetInfo))
)]
pub(crate) async fn show(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Path(token): Path<String>,
) -> Result<Response, ApiError> {
    let lookup = password_resets::usable(&state.db, &token, now());
    let reset = match admitted(&state, KIND, ip, lookup).await? {
        Ok(reset) => reset,
        Err(refused) => return Ok(refused),
    };
    if reset.oidc_only {
        return Err(managed_by_oidc());
    }
    let shown = ResetInfo {
        username: reset.username,
        expires_at: reset.expires_at,
    };
    Ok(Json(shown).into_response())
}

/// `POST /api/password-reset/{token}`: sets the password of the user of the link, which then stops
/// working, and ends every session of the user: 204. 422 `weak_password`, 403 `managed_by_oidc`.
#[utoipa::path(
    post,
    path = "/api/password-reset/{token}",
    operation_id = "password_resets_complete",
    tag = "auth",
    params(("token" = String, Path)),
    request_body = NewPassword,
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn complete(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Path(token): Path<String>,
    Json(new): Json<NewPassword>,
) -> Result<Response, ApiError> {
    let lookup = password_resets::usable(&state.db, &token, now());
    let reset = match admitted(&state, KIND, ip, lookup).await? {
        Ok(reset) => reset,
        Err(refused) => return Ok(refused),
    };
    if reset.oidc_only {
        return Err(managed_by_oidc());
    }
    password::check(&new.password, &reset.username).map_err(weak_password)?;
    let hash = password::hash_blocking(new.password).await;
    let (user_id, ended) = password_resets::complete(&state.db, &token, &hash, now())
        .await
        .map_err(ApiError::internal)?
        .map_err(links::unusable)?;
    state.signouts.sign_out(user_id);
    tracing::info!(user = user_id, client_ip = %ip, ended, "password set with a link");
    Ok(StatusCode::NO_CONTENT.into_response())
}

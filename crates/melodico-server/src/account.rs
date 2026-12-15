//! `PUT /api/me/profile` and `PUT /api/me/password`: the signed-in user manages their account. Only
//! an admin changes their own email: it links the account to Authentik. For a user of OIDC the
//! provider (Authentik) manages the name and the email. See
//! docs/auth.md, "Profile and preferences".

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use melodico_core::password::{self, Verified, Weak};
use melodico_core::sessions;
use melodico_core::users::{self, Account};
use serde::Deserialize;

use crate::AppState;
use crate::auth::{CurrentUser, unauthorized};
use crate::client::ClientIp;
use crate::devices::Revoked;
use crate::error::ApiError;
use crate::login::{Me, profile};
use crate::session::Session;

/// The longest name, in characters.
const NAME_LIMIT: usize = 100;
/// The longest email address, in bytes (RFC 5321).
const EMAIL_LIMIT: usize = 254;

/// The body of a change of profile.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Profile {
    display_name: String,
    /// Null or empty: no email.
    email: Option<String>,
}

/// The body of a change of password.
#[derive(Deserialize, utoipa::ToSchema)]
#[schema(as = PasswordChange)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewPassword {
    current: String,
    new: String,
    /// Ends the other sessions of the user.
    #[serde(default)]
    revoke_others: bool,
}

/// `PUT /api/me/profile`: replaces the name and the email; the new profile. 403 `managed_by_oidc`
/// for a user of OIDC, 403 `email_admin_only` for a user not admin who sends another email than
/// the saved one, 422 `invalid_request` for a name or an email not valid.
#[utoipa::path(
    put,
    path = "/api/me/profile",
    operation_id = "account_set_profile",
    tag = "me",
    request_body = Profile,
    responses((status = 200, description = "OK", body = Me))
)]
pub(crate) async fn set_profile(
    viewer: CurrentUser,
    State(state): State<AppState>,
    Json(new): Json<Profile>,
) -> Result<Json<Me>, ApiError> {
    if account(&state, viewer.user_id).await?.oidc {
        return Err(managed_by_oidc());
    }
    let name = new.display_name.trim();
    let length = name.chars().count();
    if length == 0 || length > NAME_LIMIT || name.chars().any(char::is_control) {
        return Err(invalid("the name needs 1 to 100 characters"));
    }
    let email = optional_email(new.email.as_deref())?;
    // Else a user could take the email of another account, and that account at its first sign-in
    // with Authentik.
    if !viewer.is_admin() {
        let saved = users::by_id(&state.db, viewer.user_id)
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(unauthorized)?
            .email;
        if email != saved.as_deref() {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "email_admin_only",
                "only an admin changes the email",
            ));
        }
    }
    users::set_profile(&state.db, viewer.user_id, name, email)
        .await
        .map_err(ApiError::internal)?;
    tracing::info!(user = viewer.user_id, "profile changed");
    profile(&state, viewer.user_id).await.map(Json)
}

/// `PUT /api/me/password`: replaces the password after a check of the current one, which counts
/// towards the limits on failed sign-ins; `{"revoked": n}`, the other sessions ended. 403
/// `managed_by_oidc` for a user without a password of melodico, 403 `wrong_password`, 422
/// `weak_password`, 429 `too_many_attempts`.
#[utoipa::path(
    put,
    path = "/api/me/password",
    operation_id = "account_set_password",
    tag = "me",
    request_body = NewPassword,
    responses((status = 200, description = "OK", body = Revoked))
)]
pub(crate) async fn set_password(
    viewer: CurrentUser,
    Extension(session): Extension<Session>,
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(change): Json<NewPassword>,
) -> Result<Response, ApiError> {
    let Account {
        username,
        password_hash,
        ..
    } = account(&state, viewer.user_id).await?;
    let Some(hash) = password_hash else {
        return Err(managed_by_oidc());
    };
    password::check(&change.new, &username).map_err(weak)?;
    if let Err(refused) = state.limits.admit("password change", ip, &username).await {
        return Ok(refused);
    }
    // A failure is already counted by `admit`.
    if password::verify_blocking(change.current, Some(hash)).await == Verified::Wrong {
        tracing::warn!(user = viewer.user_id, client_ip = %ip, "password not changed: wrong current password");
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "wrong_password",
            "the current password is wrong",
        ));
    }
    state.limits.succeeded(ip, &username);
    let hash = password::hash_blocking(change.new).await;
    users::set_password_hash(&state.db, viewer.user_id, &hash)
        .await
        .map_err(ApiError::internal)?;
    let revoked = if change.revoke_others {
        let ended = sessions::revoke_others(&state.db, viewer.user_id, &session.id)
            .await
            .map_err(ApiError::internal)?;
        state.signouts.sign_out(viewer.user_id);
        ended
    } else {
        0
    };
    tracing::info!(user = viewer.user_id, revoked, "password changed");
    Ok(Json(Revoked { revoked }).into_response())
}

async fn account(state: &AppState, id: i64) -> Result<Account, ApiError> {
    users::account(&state.db, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(unauthorized)
}

/// An email of a request, trimmed: None when null or empty, 422 `invalid_request` when not valid.
pub(crate) fn optional_email(email: Option<&str>) -> Result<Option<&str>, ApiError> {
    let email = email.map(str::trim).filter(|e| !e.is_empty());
    if email.is_some_and(|email| !looks_like_email(email)) {
        return Err(invalid("not an email address"));
    }
    Ok(email)
}

/// One `@` between a local part and a domain, no spaces: the provider of the mail checks the rest.
fn looks_like_email(email: &str) -> bool {
    email.len() <= EMAIL_LIMIT
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty() && !domain.is_empty() && !domain.contains('@')
        })
}

pub(crate) fn managed_by_oidc() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "managed_by_oidc",
        "the identity provider manages this account",
    )
}

fn invalid(message: &str) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", message)
}

fn weak(weak: Weak) -> ApiError {
    let message = match weak {
        Weak::TooShort => format!(
            "the new password needs at least {} characters",
            password::MIN_LENGTH
        ),
        Weak::TooLong => format!(
            "the new password has more than {} characters",
            password::MAX_LENGTH
        ),
        Weak::SameAsUsername => "the new password is the username".to_owned(),
    };
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "weak_password", message)
}

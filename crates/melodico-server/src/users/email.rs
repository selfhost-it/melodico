//! `PUT /api/admin/users/{id}/email`: an admin sets or corrects the email of a user, by
//! which the first sign-in with Authentik links the account; a user who is not an admin does not
//! change their own. See docs/auth.md, "Users".

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::users::admin;
use serde::Deserialize;

use crate::AppState;
use crate::account::{managed_by_oidc, optional_email};
use crate::auth::RequireAdmin;
use crate::error::ApiError;

/// The body of a change of email.
#[derive(Deserialize, utoipa::ToSchema)]
#[schema(as = UserEmail)]
#[serde(deny_unknown_fields)]
pub(crate) struct Email {
    /// Null or empty: no email.
    email: Option<String>,
}

/// `PUT /api/admin/users/{id}/email`: replaces the email of the user. 403 `managed_by_oidc` for a
/// user linked to Authentik, 404 `not_found`, 422 `invalid_request` for an email not valid.
#[utoipa::path(
    put,
    path = "/api/admin/users/{id}/email",
    operation_id = "users_set_email",
    tag = "admin",
    params(("id" = i64, Path)),
    request_body = Email,
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn set(
    RequireAdmin(me): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(new): Json<Email>,
) -> Result<StatusCode, ApiError> {
    let email = optional_email(new.email.as_deref())?;
    if !admin::set_email(&state.db, id, email).await? {
        return Err(managed_by_oidc());
    }
    tracing::info!(user = id, admin = me.user_id, "email changed by an admin");
    Ok(StatusCode::NO_CONTENT)
}

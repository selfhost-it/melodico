//! `POST /api/admin/users`: an admin creates a user with a username, a password, an
//! optional email and its rights, then tells the user the password; the user changes it from the
//! Profile. See docs/auth.md, "Users".

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use melodico_core::access::{Libraries, Overrides, Quality, Rights, Role};
use melodico_core::password;
use melodico_core::users::{self, admin};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::account::optional_email;
use crate::auth::RequireAdmin;
use crate::error::ApiError;
use crate::setup::weak_password;

/// The body of a new user: its rights default to every library, the original quality and the
/// permissions of the role.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewAccount {
    username: String,
    password: String,
    /// Null or empty: no email.
    #[serde(default)]
    email: Option<String>,
    role: Role,
    #[serde(default)]
    #[schema(inline)]
    overrides: Overrides,
    #[serde(default = "every_library")]
    libraries: Libraries,
    #[serde(default = "original")]
    max_quality: Quality,
}

/// The id of the user created.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct CreatedUser {
    id: i64,
}

/// `POST /api/admin/users`: a new user, 201 with its id; no session opens. 422 `invalid_username`,
/// `weak_password` or `invalid_request` (the email), 409 `username_taken`.
#[utoipa::path(
    post,
    path = "/api/admin/users",
    operation_id = "users_create",
    tag = "admin",
    request_body = NewAccount,
    responses((status = 201, description = "Created", body = CreatedUser))
)]
pub(crate) async fn create(
    RequireAdmin(me): RequireAdmin,
    State(state): State<AppState>,
    Json(new): Json<NewAccount>,
) -> Result<(StatusCode, Json<CreatedUser>), ApiError> {
    let username = new.username.trim();
    if username.is_empty() {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_username",
            "the username is empty",
        ));
    }
    password::check(&new.password, username).map_err(weak_password)?;
    let email = optional_email(new.email.as_deref())?;
    // Checked before the hash too, to answer at once.
    let existing = users::credentials(&state.db, username)
        .await
        .map_err(ApiError::internal)?;
    if existing.is_some() {
        return Err(username_taken());
    }
    let hash = password::hash_blocking(new.password).await;
    let rights = Rights {
        role: new.role,
        overrides: new.overrides,
        libraries: new.libraries,
        max_quality: new.max_quality,
    };
    let id = admin::create(&state.db, username, &hash, email, &rights)
        .await?
        .ok_or_else(username_taken)?;
    tracing::info!(
        user = id,
        admin = me.user_id,
        role = rights.role.as_str(),
        "user created by an admin"
    );
    Ok((StatusCode::CREATED, Json(CreatedUser { id })))
}

fn every_library() -> Libraries {
    Libraries::ALL
}

fn original() -> Quality {
    Quality::Original
}

fn username_taken() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "username_taken",
        "this username is taken",
    )
}

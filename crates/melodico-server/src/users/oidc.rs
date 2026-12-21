//! An admin can remove the provider identity without ending the user's sessions.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::users::oidc::{self, Unlink};

use crate::AppState;
use crate::auth::RequireAdmin;
use crate::error::ApiError;

/// Unlink the account. A later sign-in with the same verified email can link it again.
#[utoipa::path(
    delete,
    path = "/api/admin/users/{id}/oidc",
    operation_id = "users_unlink_oidc",
    tag = "admin",
    params(("id" = i64, Path)),
    responses(
        (status = 204, description = "Unlinked or already unlinked"),
        (status = 404, description = "No such user"),
        (status = 409, description = "no_local_password")
    )
)]
pub(crate) async fn unlink(
    RequireAdmin(me): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    match oidc::unlink(&state.db, id).await? {
        Unlink::NoLocalPassword => {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "no_local_password",
                "the user needs a local password to unlink the account",
            ));
        }
        Unlink::NotLinked => {}
        Unlink::Removed { issuer, subject } => tracing::info!(
            user = id,
            admin = me.user_id,
            issuer = issuer.as_deref(),
            subject,
            "OIDC identity unlinked"
        ),
    }
    Ok(StatusCode::NO_CONTENT)
}

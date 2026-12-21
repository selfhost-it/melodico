//! A call to an AI function, the one way a feature reaches a provider: the user may use
//! the AI, the function has a provider whose costs were accepted, the call fits in the daily limits
//! and counts before it starts. One log line per call, without content. See docs/ai.md.

use std::time::Instant;

use axum::http::StatusCode;
use melodico_core::access::Permission;
use melodico_core::ai::usage::{self, Reached};
use melodico_core::ai::{self, Function};
use melodico_providers::ai::{AiError, ImageModel, TextModel};

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The model of a function: an image model for `cover_image`, else a text model.
pub enum Model {
    Text(Box<dyn TextModel>),
    Image(Box<dyn ImageModel>),
}

/// Runs `call` with the model of `function` for `user`, on the day `day` (`usage::today()`).
///
/// Errors: 403 `forbidden` without the permission "use the AI"; 409 `ai_unavailable` if the
/// function has no provider, or its provider is no longer configured or its costs accepted; 429
/// `ai_user_limit` or `ai_server_limit` at the daily limits; 502 `provider_error` if the provider
/// fails.
pub async fn call<T, F, Fut>(
    state: &AppState,
    user: &CurrentUser,
    function: Function,
    day: &str,
    call: F,
) -> Result<(T, ai::Assignment), ApiError>
where
    F: FnOnce(Model) -> Fut,
    Fut: Future<Output = Result<T, AiError>>,
{
    if !user.access.permissions.contains(Permission::UseAi) {
        let message = "you may not use the AI features";
        return Err(ApiError::new(StatusCode::FORBIDDEN, "forbidden", message));
    }
    let unavailable = || {
        let message = "this AI function is not set up: an admin picks its provider in Settings";
        ApiError::new(StatusCode::CONFLICT, "ai_unavailable", message)
    };
    let assignment = ai::assignment(&state.db, function)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(unavailable)?;
    let (provider, name) = (assignment.provider, assignment.model.as_str());
    if !super::admin::usable(state, provider).await? {
        return Err(unavailable());
    }
    let model = if function.image() {
        state.ai.image(provider, name).map(Model::Image)
    } else {
        state.ai.text(provider, name).map(Model::Text)
    }
    .ok_or_else(unavailable)?;
    let limits = usage::limits(&state.db).await;
    let taken = usage::take(&state.db, user.user_id, function, day, limits)
        .await
        .map_err(ApiError::internal)?;
    if let Err(reached) = taken {
        let (code, message) = match reached {
            Reached::User => (
                "ai_user_limit",
                "you reached today's limit for this function",
            ),
            Reached::Server => ("ai_server_limit", "the server reached today's limit"),
        };
        return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, code, message));
    }
    let start = Instant::now();
    let result = call(model).await;
    let outcome = result.as_ref().map_or_else(AiError::code, |_| "ok");
    tracing::info!(
        user_id = user.user_id,
        function = function.as_str(),
        provider = provider.as_str(),
        model = name,
        outcome,
        elapsed_ms = start.elapsed().as_millis(),
        "ai call"
    );
    match result {
        Ok(value) => Ok((value, assignment)),
        Err(e) => {
            usage::give_back(&state.db, user.user_id, function, day)
                .await
                .map_err(ApiError::internal)?;
            Err(
                ApiError::new(StatusCode::BAD_GATEWAY, "provider_error", e.to_string())
                    .with_details(serde_json::json!({"reason":e.code()})),
            )
        }
    }
}

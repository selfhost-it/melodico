//! A call to an AI function, the one way a feature reaches a provider: the user may use
//! the AI, the function has a provider whose costs were accepted, the call fits in the daily limits
//! and counts before it starts. One log line per call, without content. See docs/ai.md.

use std::time::Instant;

use axum::http::StatusCode;
use melodico_core::access::Permission;
use melodico_core::ai::usage::{self, Reached};
use melodico_core::ai::{self, Function};
use melodico_core::db::Db;
use melodico_core::metrics::providers::Rejection;
use melodico_providers::ai::{AiError, ImageModel, TextModel};

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The model of a function: an image model for `cover_image`, else a text model.
pub enum Model {
    Text(Box<dyn TextModel>),
    Image(Box<dyn ImageModel>),
}

/// Keep the charge only for a successful provider call. Dropping the request
/// while the model is pending (the 30 s API deadline, for instance) releases it.
struct Reservation {
    db: Db,
    user_id: i64,
    function: Function,
    day: String,
    pending: bool,
}

impl Reservation {
    async fn take(db: &Db, user_id: i64, function: Function, day: &str) -> Result<Self, ApiError> {
        let limits = usage::limits(db).await;
        let db = db.clone();
        let day = day.to_owned();
        // SQL may commit even if the request disappears mid-write. Let the write
        // finish and drop its reservation if nobody is waiting for it any more.
        tokio::spawn(async move {
            let taken = usage::take(&db, user_id, function, &day, limits)
                .await
                .map_err(ApiError::internal)?;
            if let Err(reached) = taken {
                Rejection::Quota.record(function);
                let (code, message) = match reached {
                    Reached::User => (
                        "ai_user_limit",
                        "you reached today's limit for this function",
                    ),
                    Reached::Server => ("ai_server_limit", "the server reached today's limit"),
                };
                return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, code, message));
            }
            Ok(Self {
                db,
                user_id,
                function,
                day,
                pending: true,
            })
        })
        .await
        .map_err(ApiError::internal)?
    }

    // Disarm before spawning the refund. A timeout while returning a normal
    // provider error cannot cancel this transaction or release a second unit.
    fn release(&mut self) -> tokio::task::JoinHandle<Result<(), ApiError>> {
        self.pending = false;
        let db = self.db.clone();
        let day = std::mem::take(&mut self.day);
        let (user_id, function) = (self.user_id, self.function);
        tokio::spawn(async move {
            usage::give_back(&db, user_id, function, &day)
                .await
                .map_err(ApiError::internal)
        })
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if self.pending {
            drop(self.release());
        }
    }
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
        Rejection::Other.record(function);
        let message = "you may not use the AI features";
        return Err(ApiError::new(StatusCode::FORBIDDEN, "forbidden", message));
    }
    let unavailable = || {
        Rejection::Configuration.record(function);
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
    let mut reservation = Reservation::take(&state.db, user.user_id, function, day).await?;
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
        Ok(value) => {
            reservation.pending = false;
            Ok((value, assignment))
        }
        Err(e) => {
            reservation.release().await.map_err(ApiError::internal)??;
            Err(
                ApiError::new(StatusCode::BAD_GATEWAY, "provider_error", e.to_string())
                    .with_details(serde_json::json!({"reason":e.code()})),
            )
        }
    }
}

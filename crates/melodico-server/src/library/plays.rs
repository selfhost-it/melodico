//! `POST /api/plays`: the web player records a play once the user listened to half of
//! the track or to 4 minutes, then the time listened after it. The rule lives in the player (`web/src/lib/player/plays.ts`); the
//! server checks the play and stores it with `melodico_core::library::plays`, which Subsonic
//! `scrobble` shares.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use melodico_core::library::plays::{self, Play, Source};
use serde::Deserialize;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::session::now;

/// The client of the plays of the web player.
pub(crate) const WEB_CLIENT: &str = "melodico web";

/// A play of the web player.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = NewPlay)]
pub(crate) struct NewPlay {
    track_id: i64,
    /// When the play started, in Unix seconds; not in the future.
    played_at: i64,
    /// The time actually listened, in milliseconds: at most the duration of the track and 30 s.
    listened_ms: i64,
}

/// `POST /api/plays`: records a play of the user. The same play sent again counts once, and keeps
/// the longer `listened_ms`.
#[utoipa::path(
    post,
    path = "/api/plays",
    operation_id = "plays_record",
    tag = "library",
    request_body = NewPlay,
    responses((status = 204, description = "Recorded, or already there"))
)]
pub(crate) async fn record(
    user: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<NewPlay>,
) -> Result<StatusCode, ApiError> {
    let play = Play {
        user: user.user_id,
        track: body.track_id,
        played_at: body.played_at,
        listened_ms: body.listened_ms,
        source: Source::Web,
        client: Some(WEB_CLIENT),
    };
    plays::record(&state.db, &play, now()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Clears the signed-in user's music history, including plays from Subsonic apps.
#[utoipa::path(
    delete,
    path = "/api/me/plays",
    operation_id = "plays_clear",
    tag = "me",
    responses((status = 204, description = "History cleared"))
)]
pub(crate) async fn clear(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<StatusCode, ApiError> {
    plays::clear(&state.db, user.user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

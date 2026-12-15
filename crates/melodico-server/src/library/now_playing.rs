//! `PUT /api/me/now-playing`: the web player tells what it plays every 30 seconds and at
//! each change of state. The register (`melodico_core::now_playing`) keeps one entry per session.

use std::time::Instant;

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use melodico_core::library::plays;
use melodico_core::now_playing::{self, Entry};
use serde::Deserialize;

use super::plays::WEB_CLIENT;
use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::session::{Session, now};

/// What the player does.
#[derive(Clone, Copy, Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = PlayerStatus)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    Playing,
    Paused,
    /// Nothing plays: the entry of the session ends.
    Stopped,
}

/// The state of the web player.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = NowPlayingUpdate)]
pub(crate) struct Update {
    /// The track; required unless `stopped`.
    #[serde(default)]
    track_id: Option<i64>,
    state: Status,
    #[serde(default)]
    position_ms: i64,
}

/// `PUT /api/me/now-playing`: what the player of this session plays now.
#[utoipa::path(
    put,
    path = "/api/me/now-playing",
    operation_id = "now_playing_update",
    tag = "library",
    request_body = Update,
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn update(
    user: CurrentUser,
    Extension(session): Extension<Session>,
    State(state): State<AppState>,
    Json(body): Json<Update>,
) -> Result<StatusCode, ApiError> {
    let playing = match body.state {
        Status::Playing => Some(now_playing::State::Playing),
        Status::Paused => Some(now_playing::State::Paused),
        Status::Stopped => None,
    };
    let entry = match (playing, body.track_id) {
        (None, _) => None,
        (Some(_), None) => return Err(invalid("track_id is required unless stopped")),
        (Some(_), Some(_)) if body.position_ms < 0 => {
            return Err(invalid("position_ms is negative"));
        }
        (Some(playing), Some(track)) => {
            plays::duration(&state.db, track).await?;
            Some(Entry {
                user_id: user.user_id,
                track_id: track,
                state: playing,
                position_ms: body.position_ms,
                client: WEB_CLIENT.to_owned(),
                updated_at: now(),
            })
        }
    };
    let key = format!("session:{}", session.id);
    state.now_playing.set(&key, entry, Instant::now());
    Ok(StatusCode::NO_CONTENT)
}

fn invalid(message: &'static str) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", message)
}

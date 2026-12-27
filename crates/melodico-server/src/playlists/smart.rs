//! The preview of a smart playlist while its rules are edited. See
//! docs/smart-playlists.md.

use axum::Json;
use axum::extract::{Query, State};
use melodico_core::library::Named;
use melodico_core::playlists::Error;
use melodico_core::playlists::smart::{self, Definition, PREVIEW, Preview};
use serde::Deserialize;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The smart playlist the rules are for, and the tracks to show: those from `offset`, at most
/// `limit` (1 to 500, default 50).
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Window {
    /// The smart playlist being edited, if saved: the order "a caso" is then that of its page
    /// today.
    playlist: Option<i64>,
    #[serde(default)]
    offset: i64,
    #[serde(default = "first")]
    limit: i64,
}

fn first() -> i64 {
    PREVIEW
}

/// `POST /api/smart/preview`: what the rules give now with the data of the user: the tracks, their
/// length, those of the window asked for, the tracks of each rule and the name they suggest.
/// `invalid_rules` with their problems.
#[utoipa::path(
    post,
    path = "/api/smart/preview",
    operation_id = "smart_preview",
    tag = "playlists",
    params(Window),
    request_body = Definition,
    responses((status = 200, description = "OK", body = Preview))
)]
pub(crate) async fn preview(
    user: CurrentUser,
    State(state): State<AppState>,
    Query(window): Query<Window>,
    Json(rules): Json<Definition>,
) -> Result<Json<Preview>, ApiError> {
    if window.offset < 0 || !(1..=500).contains(&window.limit) {
        return Err(Error::Invalid("offset is 0 or more, limit goes from 1 to 500").into());
    }
    let (id, offset, limit) = (window.playlist.unwrap_or(0), window.offset, window.limit);
    let preview = smart::preview(&state.db, user.user_id, &rules, id, offset, limit).await?;
    Ok(Json(preview))
}

/// Artists available to smart rules, including guests and artists on compilations.
#[utoipa::path(
    get,
    path = "/api/smart/artists",
    operation_id = "smart_artists",
    tag = "playlists",
    responses((status = 200, description = "OK", body = [Named]))
)]
pub(crate) async fn artists(State(state): State<AppState>) -> Result<Json<Vec<Named>>, ApiError> {
    Ok(Json(smart::artists(&state.db).await?))
}

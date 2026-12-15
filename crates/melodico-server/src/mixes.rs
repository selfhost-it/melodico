//! `GET /api/me/mixes` and `GET /api/mixes/{kind}`: the mixes of the Home and their
//! tracks, drawn for the day in the user's time zone. See docs/library-api.md, "Mixes".

use axum::Json;
use axum::extract::{Path, Query, State};
use melodico_core::home::Clock;
use melodico_core::mixes::{self, Kind, Mix, MixTracks};
use serde::Deserialize;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::session::now;

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct MixesQuery {
    /// The IANA time zone of the user, such as `Europe/Rome`.
    tz: String,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct MixQuery {
    /// The IANA time zone of the user, such as `Europe/Rome`.
    tz: String,
    /// The artist of `artist_radio`; without it, the artist the user played most in the 7 days
    /// before today. The other mixes take none.
    seed: Option<i64>,
}

/// `GET /api/me/mixes`: the mixes of the user today, the featured one first; a mix without tracks
/// is left out.
#[utoipa::path(
    get,
    path = "/api/me/mixes",
    operation_id = "mixes_list",
    tag = "me",
    params(MixesQuery),
    responses((status = 200, description = "OK", body = Vec<Mix>))
)]
pub(crate) async fn list(
    user: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<MixesQuery>,
) -> Result<Json<Vec<Mix>>, ApiError> {
    let clock = Clock::new(&query.tz, now())?;
    Ok(Json(mixes::list(&state.db, user.user_id, &clock).await?))
}

/// `GET /api/mixes/{kind}`: a mix of the user today with its tracks, in the order they play.
#[utoipa::path(
    get,
    path = "/api/mixes/{kind}",
    operation_id = "mixes_show",
    tag = "library",
    params(("kind" = Kind, Path), MixQuery),
    responses((status = 200, description = "OK", body = MixTracks))
)]
pub(crate) async fn show(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(kind): Path<Kind>,
    Query(query): Query<MixQuery>,
) -> Result<Json<MixTracks>, ApiError> {
    let clock = Clock::new(&query.tz, now())?;
    let mix = mixes::tracks(&state.db, user.user_id, &clock, kind, query.seed).await?;
    Ok(Json(mix))
}

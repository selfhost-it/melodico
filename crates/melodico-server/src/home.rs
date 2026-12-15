//! `GET /api/me/home`: the data of the Home page of the signed-in user, in the user's time
//! zone. See docs/library-api.md, "Home".

use axum::Json;
use axum::extract::{Query, State};
use melodico_core::access::Library;
use melodico_core::home::{self, Clock, Home, Sections};
use serde::Deserialize;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::session::now;

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct HomeQuery {
    /// The IANA time zone of the user, such as `Europe/Rome`.
    tz: String,
}

/// `GET /api/me/home`: the Home of the user. Without the music library only `last_radio` is
/// there, and without the radio library `last_radio` is null.
#[utoipa::path(
    get,
    path = "/api/me/home",
    operation_id = "home_get",
    tag = "me",
    params(HomeQuery),
    responses((status = 200, description = "OK", body = Home))
)]
pub(crate) async fn show(
    user: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<HomeQuery>,
) -> Result<Json<Home>, ApiError> {
    let clock = Clock::new(&query.tz, now())?;
    let libraries = user.access.libraries;
    let sections = Sections {
        music: libraries.contains(Library::Music),
        radio: libraries.contains(Library::Radio),
    };
    Ok(Json(
        home::home(&state.db, user.user_id, &clock, sections).await?,
    ))
}

//! The catalog as the radio page browses it: the overview, the places of a
//! continent, the stations of a place, the search and "Sorprendimi".

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use melodico_core::radio::Summary;
use melodico_core::radio::browse::{self, Filter, Overview, Place, Surprise};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The places of a continent on the map.
const PLACES: i64 = 60;
/// The stations of a list.
const STATIONS: i64 = 60;
/// What the search gives of each kind.
const FOUND: i64 = 12;

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Where {
    /// `AF`, `AN`, `AS`, `EU`, `NA`, `OC` or `SA`.
    continent: Option<String>,
    /// ISO 3166-1 alpha-2.
    country: Option<String>,
    /// One place of the country; empty for the country alone.
    place: Option<String>,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Which {
    continent: Option<String>,
    /// ISO 3166-1 alpha-2.
    country: Option<String>,
    /// A place of the country; empty for the stations of the country without one.
    place: Option<String>,
    /// Only the stations the user never started.
    #[serde(default)]
    fresh: bool,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Text {
    /// Part of the name of a place, a country or a station.
    q: String,
}

/// What the search finds.
#[derive(Serialize, utoipa::ToSchema)]
#[schema(as = RadioFound)]
pub(crate) struct Found {
    places: Vec<Place>,
    stations: Vec<Summary>,
}

/// `GET /api/radio/overview`: the stations and countries of the catalog, and the continents with their
/// countries.
#[utoipa::path(
    get,
    path = "/api/radio/overview",
    operation_id = "radio_overview",
    tag = "radio",
    responses((status = 200, description = "OK", body = Overview))
)]
pub(crate) async fn overview(
    _user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<Overview>, ApiError> {
    let overview = browse::overview(&state.db).await;
    Ok(Json(overview.map_err(ApiError::internal)?))
}

/// `GET /api/radio/places`: the places of a continent or a country with the most stations, or one
/// place.
#[utoipa::path(
    get,
    path = "/api/radio/places",
    operation_id = "radio_places",
    tag = "radio",
    params(Where),
    responses((status = 200, description = "OK", body = Vec<Place>))
)]
pub(crate) async fn places(
    _user: CurrentUser,
    State(state): State<AppState>,
    Query(of): Query<Where>,
) -> Result<Json<Vec<Place>>, ApiError> {
    let filter = Filter {
        continent: of.continent.as_deref(),
        country: of.country.as_deref(),
        place: of.place.as_deref(),
        ..Filter::default()
    };
    let places = browse::places(&state.db, &filter, PLACES).await;
    Ok(Json(places.map_err(ApiError::internal)?))
}

/// `GET /api/radio/stations`: the stations of a continent, a country or a place, the most voted
/// first.
#[utoipa::path(
    get,
    path = "/api/radio/stations",
    operation_id = "radio_stations",
    tag = "radio",
    params(Which),
    responses((status = 200, description = "OK", body = Vec<Summary>))
)]
pub(crate) async fn stations(
    user: CurrentUser,
    State(state): State<AppState>,
    Query(which): Query<Which>,
) -> Result<Json<Vec<Summary>>, ApiError> {
    let filter = Filter {
        continent: which.continent.as_deref(),
        country: which.country.as_deref(),
        place: which.place.as_deref(),
        name: None,
        fresh: which.fresh,
    };
    let list = browse::stations(&state.db, user.user_id, &filter, STATIONS).await;
    Ok(Json(list.map_err(ApiError::internal)?))
}

/// `GET /api/radio/search?q=`: the places and the stations whose name holds the text.
#[utoipa::path(
    get,
    path = "/api/radio/search",
    operation_id = "radio_search",
    tag = "radio",
    params(Text),
    responses((status = 200, description = "OK", body = Found))
)]
pub(crate) async fn search(
    user: CurrentUser,
    State(state): State<AppState>,
    Query(text): Query<Text>,
) -> Result<Json<Found>, ApiError> {
    let q = text.q.trim();
    if q.is_empty() {
        return Ok(Json(Found {
            places: Vec::new(),
            stations: Vec::new(),
        }));
    }
    let filter = Filter {
        name: Some(q),
        ..Filter::default()
    };
    let (places, stations) = tokio::try_join!(
        browse::places(&state.db, &filter, FOUND),
        browse::stations(&state.db, user.user_id, &filter, FOUND)
    )
    .map_err(ApiError::internal)?;
    Ok(Json(Found { places, stations }))
}

/// `GET /api/radio/surprise`: a station that worked at its last check and that the user never
/// started; 404 once the user has heard them all.
#[utoipa::path(
    get,
    path = "/api/radio/surprise",
    operation_id = "radio_surprise",
    tag = "radio",
    responses((status = 200, description = "OK", body = Surprise))
)]
pub(crate) async fn surprise(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<Surprise>, ApiError> {
    let found = browse::surprise(&state.db, user.user_id).await;
    match found.map_err(ApiError::internal)? {
        Some(surprise) => Ok(Json(surprise)),
        None => Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "every station has been heard",
        )),
    }
}

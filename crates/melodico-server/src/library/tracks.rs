//! The tracks and the genres.

use axum::Json;
use axum::extract::{Query, State};
use melodico_core::library::Error;
use melodico_core::library::genres::{self, Genre};
use melodico_core::library::page::Page;
use melodico_core::library::tracks::{self, Track, TrackQuery};

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// `GET /api/tracks`: a page of the tracks, filtered and sorted.
#[utoipa::path(
    get,
    path = "/api/tracks",
    operation_id = "tracks_list",
    tag = "library",
    params(TrackQuery),
    responses((status = 200, description = "OK", body = Page<Track>))
)]
pub(crate) async fn list(
    user: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<TrackQuery>,
) -> Result<Json<Page<Track>>, ApiError> {
    validate(&query)?;
    Ok(Json(tracks::list(&state.db, user.user_id, &query).await?))
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub(crate) struct TrackCount {
    total: i64,
}

/// Count the tracks matching the list filters. Sort and pagination are ignored.
#[utoipa::path(
    get,
    path = "/api/tracks/count",
    operation_id = "tracks_count",
    tag = "library",
    params(TrackQuery),
    responses((status = 200, description = "OK", body = TrackCount))
)]
pub(crate) async fn count(
    user: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<TrackQuery>,
) -> Result<Json<TrackCount>, ApiError> {
    validate(&query)?;
    let total = tracks::count(&state.db, user.user_id, &query).await?;
    Ok(Json(TrackCount { total }))
}

fn validate(query: &TrackQuery) -> Result<(), ApiError> {
    if query.min_rating.is_some_and(|r| !(1..=5).contains(&r)) {
        return Err(Error::Invalid("min_rating goes from 1 to 5").into());
    }
    Ok(())
}

/// `GET /api/genres`: the genres of the library, by name.
#[utoipa::path(
    get,
    path = "/api/genres",
    operation_id = "tracks_genres",
    tag = "library",
    responses((status = 200, description = "OK", body = Vec<Genre>))
)]
pub(crate) async fn genres(State(state): State<AppState>) -> Result<Json<Vec<Genre>>, ApiError> {
    Ok(Json(genres::list(&state.db).await?))
}

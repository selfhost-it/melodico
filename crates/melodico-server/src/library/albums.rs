//! The albums: the grid, the page of an album and the size of the library.

use axum::Json;
use axum::extract::{Path, Query, State};
use melodico_core::library::albums::{self, AlbumCard, AlbumPage, AlbumQuery};
use melodico_core::library::page::Page;
use melodico_core::library::{self, Error, Summary};

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// `GET /api/albums`: a page of the album grid, filtered and sorted.
#[utoipa::path(
    get,
    path = "/api/albums",
    operation_id = "albums_list",
    tag = "library",
    params(AlbumQuery),
    responses((status = 200, description = "OK", body = Page<AlbumCard>))
)]
pub(crate) async fn list(
    user: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<AlbumQuery>,
) -> Result<Json<Page<AlbumCard>>, ApiError> {
    if query.min_rating.is_some_and(|r| !(1..=5).contains(&r)) {
        return Err(Error::Invalid("min_rating goes from 1 to 5").into());
    }
    Ok(Json(albums::list(&state.db, user.user_id, &query).await?))
}

/// `GET /api/albums/{id}`: the page of an album, its tracks by disc.
#[utoipa::path(
    get,
    path = "/api/albums/{id}",
    operation_id = "albums_show",
    tag = "library",
    params(("id" = i64, Path)),
    responses((status = 200, description = "OK", body = AlbumPage))
)]
pub(crate) async fn show(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<AlbumPage>, ApiError> {
    Ok(Json(albums::album(&state.db, user.user_id, id).await?))
}

/// `GET /api/library/summary`: the albums, artists, tracks and hours of the library.
#[utoipa::path(
    get,
    path = "/api/library/summary",
    operation_id = "albums_summary",
    tag = "library",
    responses((status = 200, description = "OK", body = Summary))
)]
pub(crate) async fn summary(State(state): State<AppState>) -> Result<Json<Summary>, ApiError> {
    Ok(Json(library::summary(&state.db).await?))
}

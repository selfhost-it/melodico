//! The artists.

use axum::Json;
use axum::extract::{Path, Query, State};
use melodico_core::library::artists::{self, ArtistCard, ArtistPage, ArtistQuery};
use melodico_core::library::page::Page;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// `GET /api/artists`: a page of the main artists of at least one album.
#[utoipa::path(
    get,
    path = "/api/artists",
    operation_id = "artists_list",
    tag = "library",
    params(ArtistQuery),
    responses((status = 200, description = "OK", body = Page<ArtistCard>))
)]
pub(crate) async fn list(
    user: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<ArtistQuery>,
) -> Result<Json<Page<ArtistCard>>, ApiError> {
    Ok(Json(artists::list(&state.db, user.user_id, &query).await?))
}

/// `GET /api/artists/{id}`: the page of an artist, also of an artist who is only a guest.
#[utoipa::path(
    get,
    path = "/api/artists/{id}",
    operation_id = "artists_show",
    tag = "library",
    params(("id" = i64, Path)),
    responses((status = 200, description = "OK", body = ArtistPage))
)]
pub(crate) async fn show(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<ArtistPage>, ApiError> {
    Ok(Json(artists::artist(&state.db, user.user_id, id).await?))
}

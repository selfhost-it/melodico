//! "Cerca immagine": the artists of Deezer whose name matches an artist of the
//! library, each with its picture, and the choice of one as the image of the artist. See
//! docs/deezer.md, "Artist pictures".

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::events::Audience;
use melodico_core::library::artists;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{MAX_QUERY, deezer_error};
use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The request of a search of artists.
#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
#[schema(as = DeezerArtistSearchRequest)]
pub(crate) struct SearchRequest {
    /// The words. Empty or absent: the name of the artist.
    #[serde(default)]
    q: Option<String>,
}

/// The artists found.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerArtistSearch)]
pub(crate) struct Search {
    /// The query sent: the one asked for, or the name of the artist.
    query: String,
    /// In the order of Deezer, only those with a picture.
    results: Vec<FoundArtist>,
}

/// An artist of Deezer; its picture is `GET /api/deezer/artists/{id}/picture`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerArtist)]
pub(crate) struct FoundArtist {
    id: u64,
    name: String,
    /// The albums of the artist on Deezer.
    albums: u32,
}

/// The choice of the user.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = DeezerArtistImage)]
pub(crate) struct ImageRequest {
    /// An artist that Deezer has, with a picture.
    deezer_artist_id: u64,
}

/// `POST /api/artists/{id}/deezer/search`: the artists of Deezer that the query finds, with a picture.
#[utoipa::path(
    post,
    path = "/api/artists/{id}/deezer/search",
    operation_id = "deezer_artist_search",
    tag = "library",
    params(("id" = i64, Path)),
    request_body = SearchRequest,
    responses((status = 200, description = "OK", body = Search))
)]
pub(crate) async fn search(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<SearchRequest>,
) -> Result<Json<Search>, ApiError> {
    let artist = artists::artist(&state.db, user.user_id, id).await?;
    let query = request.q.as_deref().map_or_default(str::trim);
    if query.chars().count() > MAX_QUERY {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
            "the query is longer than 200 characters",
        ));
    }
    let query = if query.is_empty() {
        artist.artist.name
    } else {
        query.to_owned()
    };
    let found = state
        .deezer
        .find_artists(&query)
        .await
        .map_err(deezer_error)?;
    let results = found
        .into_iter()
        .filter(|a| a.picture_xl.as_deref().is_some_and(|url| !url.is_empty()))
        .map(|a| FoundArtist {
            id: a.id,
            name: a.name,
            albums: a.nb_album,
        })
        .collect();
    Ok(Json(Search { query, results }))
}

/// `PUT /api/artists/{id}/image`: the picture of the Deezer artist chosen becomes the image of the
/// artist `id`, saved in the Deezer archive. 422 for an artist without a picture. Sends
/// `library.changed`.
#[utoipa::path(
    put,
    path = "/api/artists/{id}/image",
    operation_id = "artist_image",
    tag = "library",
    params(("id" = i64, Path)),
    request_body = ImageRequest,
    responses((status = 204, description = "Set"))
)]
pub(crate) async fn image(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<ImageRequest>,
) -> Result<StatusCode, ApiError> {
    artists::artist(&state.db, user.user_id, id).await?;
    let deezer = state
        .deezer
        .artist(request.deezer_artist_id)
        .await
        .map_err(super::preview::not_found)?;
    let picture = state.deezer.picture(&deezer).await.map_err(deezer_error)?;
    let Some(path) = picture else {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no_picture",
            "the Deezer artist has no picture",
        ));
    };
    let hash = crate::images::hash_file(path)
        .await
        .map_err(ApiError::internal)?;
    let stamp = jiff::Timestamp::now().to_string();
    let deezer_id = i64::try_from(deezer.id).map_err(ApiError::internal)?;
    let mut tx = state.db.begin_write().await.map_err(ApiError::internal)?;
    artists::set_deezer_picture(&mut tx, id, deezer_id).await?;
    melodico_scanner::artists::confirm(&mut tx, id, &stamp)
        .await
        .map_err(ApiError::internal)?;
    melodico_scanner::artists::portraits::select(&mut tx, id, deezer_id, &hash, &stamp, None)
        .await
        .map_err(ApiError::internal)?;
    tx.commit().await.map_err(ApiError::internal)?;
    melodico_scanner::artists::background(
        &state.db,
        state.music_dir.as_deref(),
        Some(&state.data_dir),
        Some(id),
    );
    state.events.publish(
        "library.changed",
        Audience::All,
        &json!({ "artists": [id] }),
    );
    Ok(StatusCode::NO_CONTENT)
}

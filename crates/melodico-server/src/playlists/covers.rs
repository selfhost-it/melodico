//! Playlist cover history and explicit selection.
use super::{changed, collages::save};
use crate::{AppState, auth::CurrentUser, error::ApiError, images};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use melodico_core::metrics::caches::Cache;
use melodico_core::{
    ai::{Function, usage},
    playlists::{
        self, Choice,
        covers::{self, CoverImage, NewCover},
    },
};
use melodico_media::images::{Error, playlist};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
#[schema(as = PlaylistCovers)]
pub(crate) struct Panel {
    cover_kind: String,
    cover_id: Option<i64>,
    collage: Vec<CollageAlbum>,
    images: Vec<CoverImage>,
    usage: CoverUsage,
}

#[derive(Serialize, ToSchema)]
struct CollageAlbum {
    album_id: i64,
    hash: String,
}

#[derive(Serialize, ToSchema)]
struct CoverUsage {
    used: i64,
    limit: u32,
}

/// The current choice, the albums of the automatic cover, newest images first and today's usage.
#[utoipa::path(
    get,
    path = "/api/playlists/{id}/covers",
    operation_id = "playlists_covers",
    tag = "playlists",
    params(("id" = i64, Path)),
    responses(
        (status = 200, description = "Cover history", body = Panel),
    )
)]
pub(crate) async fn panel(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Panel>, ApiError> {
    let db = &state.db;
    let panel = covers::list(db, user.user_id, user.is_admin(), id).await?;
    let collage = panel
        .albums
        .into_iter()
        .take(4)
        .map(|a| CollageAlbum {
            album_id: a.album_id,
            hash: a.hash,
        })
        .collect();
    let count = usage::used(db, user.user_id, Function::CoverImage, &usage::today())
        .await
        .map_err(ApiError::internal)?;
    let limit = usage::limits(db).await.user_images;
    Ok(Json(Panel {
        cover_kind: panel.cover_kind,
        cover_id: panel.cover_id,
        collage,
        images: panel.images,
        usage: CoverUsage { used: count, limit },
    }))
}

#[derive(Deserialize)]
pub(crate) struct Upload {
    name: Option<String>,
}

/// Save the central square as a 1024×1024 JPEG without metadata. Leave the active cover alone.
#[utoipa::path(
    post,
    path = "/api/playlists/{id}/covers/upload",
    operation_id = "playlists_cover_upload",
    tag = "playlists",
    params(("id" = i64, Path), ("name" = Option<String>, Query)),
    request_body(
        description = "JPEG, PNG or WebP, at most 10 MiB",
        content(("image/jpeg"), ("image/png"), ("image/webp"))
    ),
    responses(
        (status = 201, description = "Saved", body = CoverImage),
        (status = 413, description = "Larger than 10 MiB"),
        (status = 422, description = "Invalid image, under 600 pixels on either side or over 50 megapixels"),
    )
)]
pub(crate) async fn upload(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(params): Query<Upload>,
    body: Bytes,
) -> Result<(StatusCode, Json<CoverImage>), ApiError> {
    // Before the decode and the file: a refused upload costs no CPU and leaves no file.
    playlists::can_change(&state.db, user.user_id, user.is_admin(), id).await?;
    let dir = state.data_dir.join(images::COVERS_DIR);
    let saved = tokio::task::spawn_blocking(move || {
        let jpeg = playlist::upload(&body)?;
        save(&dir, &jpeg).map_err(|e| Error::Internal(e.to_string()))
    })
    .await
    .map_err(ApiError::internal)?;
    let cover = match saved {
        Ok(cover) => cover,
        Err(Error::Internal(e)) => return Err(ApiError::internal(e)),
        Err(e) => {
            return Err(ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_image",
                format!("not an image melodico takes (JPEG, PNG or WebP): {e}"),
            ));
        }
    };

    let name = params
        .name
        .as_deref()
        .and_then(|s| s.rsplit(['/', '\\']).next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(200).collect::<String>());
    let image = covers::add(
        &state.db,
        user.user_id,
        user.is_admin(),
        id,
        &NewCover::upload(&cover, name.as_deref()),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(image)))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
enum CoverMode {
    Collage,
    Image,
}

#[derive(Deserialize, ToSchema)]
#[schema(as = PlaylistCoverChoice)]
#[serde(deny_unknown_fields)]
pub(crate) struct Selection {
    mode: CoverMode,
    image_id: Option<i64>,
}

/// Apply an image from this playlist's history or go back to the automatic collage.
#[utoipa::path(
    put,
    path = "/api/playlists/{id}/cover",
    operation_id = "playlists_cover_choose",
    tag = "playlists",
    params(("id" = i64, Path)),
    request_body = Selection,
    responses(
        (status = 204, description = "Applied"),
        (status = 404, description = "Unknown image or playlist"),
        (status = 422, description = "Invalid choice"),
    )
)]
pub(crate) async fn choose(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<Selection>,
) -> Result<StatusCode, ApiError> {
    let choice = match (body.mode, body.image_id) {
        (CoverMode::Collage, None) => Choice::Collage,
        (CoverMode::Image, Some(image)) => Choice::Image(image),
        _ => {
            return Err(
                playlists::Error::Invalid("image_id is required only for image mode").into(),
            );
        }
    };
    let change = playlists::choose(&state.db, user.user_id, user.is_admin(), id, choice).await?;
    state.collages.schedule(id);
    changed(&state, &user, change);
    Ok(StatusCode::NO_CONTENT)
}

/// Forget a saved image. The sweep removes its file once no playlist uses it.
#[utoipa::path(
    delete,
    path = "/api/playlists/{id}/covers/{image}",
    operation_id = "playlists_cover_delete",
    tag = "playlists",
    params(("id" = i64, Path), ("image" = i64, Path)),
    responses(
        (status = 204, description = "Deleted"),
        (status = 409, description = "Cover in use"),
        (status = 404, description = "Unknown image or playlist"),
    )
)]
pub(crate) async fn delete(
    user: CurrentUser,
    State(state): State<AppState>,
    Path((id, image)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    covers::delete(&state.db, user.user_id, user.is_admin(), id, image).await?;
    state.collages.schedule(id);
    Ok(StatusCode::NO_CONTENT)
}

/// A saved cover at the requested size. Only users who can change the cover see its history.
#[utoipa::path(
    get,
    path = "/api/images/playlist/{id}/covers/{image}",
    operation_id = "images_playlist_cover",
    tag = "playlists",
    params(("id" = i64, Path), ("image" = i64, Path), ("size" = u32, Query), ("v" = Option<String>, Query)),
    responses(
        (status = 200, description = "Saved cover", content_type = "image/webp"),
        (status = 304, description = "Not modified"),
        (status = 404, description = "Unknown image or playlist"),
    )
)]
pub(crate) async fn thumbnail(
    user: CurrentUser,
    State(state): State<AppState>,
    Path((id, image)): Path<(i64, i64)>,
    Query(params): Query<images::Params>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let cover = covers::file(&state.db, user.user_id, user.is_admin(), id, image).await?;
    let size = images::size(&params)?;
    let path =
        images::cover_path(&state.data_dir, &cover.reference).ok_or(playlists::Error::NotFound)?;
    let immutable = params.v.as_deref() == Some(cover.hash.as_str());
    images::respond(
        &state,
        Cache::Cover,
        &cover.hash,
        size,
        immutable,
        &headers,
        move || std::fs::read(path),
    )
    .await
}

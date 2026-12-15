//! The cover menu of a playlist: "Carica" uploads an image, "Collage" goes back to the
//! collage of its albums, "Copertina precedente" to the cover before the last change.
//! "Genera copertina" is in `super::ai_cover`. The image service serves the cover
//! (`crate::images::playlist`).

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::playlists;
use melodico_media::images::{Error, playlist};

use super::changed;
use super::collages::save;
use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// `PUT /api/playlists/{id}/cover`: the body, a JPEG, PNG or WebP of at most 10 MiB, becomes the
/// cover of the playlist, cut to its central square, 1024×1024, without its metadata.
#[utoipa::path(
    put,
    path = "/api/playlists/{id}/cover",
    operation_id = "playlists_cover_upload",
    tag = "playlists",
    params(("id" = i64, Path)),
    request_body(
        description = "JPEG, PNG or WebP, at most 10 MiB",
        content(("image/jpeg"), ("image/png"), ("image/webp")),
    ),
    responses(
        (status = 204, description = "Done"),
        (status = 422, description = "Not a JPEG, PNG or WebP image"),
    )
)]
pub(crate) async fn upload(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    // Before the decode and the file: a refused upload costs no CPU and leaves no file.
    playlists::can_change(&state.db, user.user_id, id).await?;
    let data_dir = state.data_dir.clone();
    let saved = tokio::task::spawn_blocking(move || {
        let jpeg = playlist::upload(&body)?;
        save(&data_dir, &jpeg).map_err(|e| Error::Internal(e.to_string()))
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
    let change = playlists::set_upload(&state.db, user.user_id, id, &cover).await?;
    // The collage it replaces may go.
    state.collages.schedule(id);
    changed(&state, &user, change);
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/playlists/{id}/cover`: "Collage", the cover goes back to the collage of the albums,
/// made again in the background.
#[utoipa::path(
    delete,
    path = "/api/playlists/{id}/cover",
    operation_id = "playlists_cover_collage",
    tag = "playlists",
    params(("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn collage(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let change = playlists::use_collage(&state.db, user.user_id, id).await?;
    state.collages.schedule(id);
    changed(&state, &user, change);
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/playlists/{id}/cover/previous`: "Copertina precedente", the cover before the last
/// change of the owner comes back, and the one it replaces becomes the previous one. 422
/// `invalid_request` if the owner never changed the cover.
#[utoipa::path(
    post,
    path = "/api/playlists/{id}/cover/previous",
    operation_id = "playlists_cover_previous",
    tag = "playlists",
    params(("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn previous(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let change = playlists::use_previous(&state.db, user.user_id, id).await?;
    // A collage that comes back is made again.
    state.collages.schedule(id);
    changed(&state, &user, change);
    Ok(StatusCode::NO_CONTENT)
}

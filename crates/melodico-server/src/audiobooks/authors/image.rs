//! Uploaded portraits are shared by content. Archived portraits stay in the provider directory.

use crate::{AppState, error::ApiError, images, playlists::collages::save};
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use melodico_core::metrics::caches::Cache;
use melodico_core::{audiobooks::authors, library::Error as LibraryError, playlists::CoverFile};
use melodico_media::images::{Error, playlist};
use melodico_scanner::covers;
use std::{io, path::PathBuf};

const DIR: &str = "audiobooks/authors";

fn upload_path(state: &AppState, reference: &str) -> Option<PathBuf> {
    let stem = reference.strip_suffix(".jpg")?;
    (stem.len() == 64 && stem.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| state.data_dir.join(DIR).join(reference))
}

#[utoipa::path(
    get, path = "/api/audiobooks/authors/{id}/image", operation_id = "audiobooks_author_image",
    tag = "audiobooks", params(("id" = i64, Path),
        ("size" = u32, Query, description = "64, 128, 256, 512 or 1024"),
        ("v" = Option<String>, Query, description = "Current portrait hash for immutable caching")),
    responses((status = 200, content_type = "image/webp"), (status = 304, description = "Not modified"))
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(params): Query<images::Params>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let size = images::size(&params)?;
    let file = authors::image(&state.db, id)
        .await?
        .ok_or(LibraryError::NotFound)?;
    if file.hash.len() != 64 || !file.hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(LibraryError::NotFound.into());
    }
    let path = if let Some(stem) = file
        .reference
        .strip_prefix("openlibrary/photos/")
        .and_then(|name| name.strip_suffix(".jpg"))
    {
        let numeric = !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit());
        if !numeric && !crate::audiobooks::openlibrary::preview::valid(stem, 'A') {
            return Err(LibraryError::NotFound.into());
        }
        state.data_dir.join(&file.reference)
    } else {
        if file.reference != format!("{}.jpg", file.hash) {
            return Err(LibraryError::NotFound.into());
        }
        upload_path(&state, &file.reference).ok_or(LibraryError::NotFound)?
    };
    let immutable = params.v.as_ref() == Some(&file.hash);
    let expected = file.hash.clone();
    images::respond(
        &state,
        Cache::Portrait,
        &file.hash,
        size,
        immutable,
        &headers,
        move || {
            let bytes = std::fs::read(path)?;
            if covers::hash(&bytes) != expected {
                return Err(io::ErrorKind::NotFound.into());
            }
            Ok(bytes)
        },
    )
    .await
}

async fn discard_unused(state: &AppState, reference: &str) {
    let Some(path) = upload_path(state, reference) else {
        return;
    };
    match authors::image_in_use(&state.db, reference).await {
        Ok(true) => (),
        Ok(false) => {
            if let Err(e) = tokio::fs::remove_file(path).await
                && e.kind() != io::ErrorKind::NotFound
            {
                tracing::warn!(error = %e, "cannot remove unused author portrait");
            }
        }
        Err(e) => tracing::warn!(error = ?e, "cannot check author portrait use"),
    }
}

async fn replace(
    state: &AppState,
    id: i64,
    file: Option<&CoverFile>,
) -> Result<StatusCode, ApiError> {
    match authors::set_image(&state.db, id, file).await {
        Ok(Some(previous)) => discard_unused(state, &previous).await,
        Ok(None) => (),
        Err(e) => {
            if let Some(file) = file {
                discard_unused(state, &file.reference).await;
            }
            return Err(e.into());
        }
    }
    super::changed(state, id);
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put, path = "/api/audiobooks/authors/{id}/image", operation_id = "audiobooks_author_upload",
    tag = "audiobooks", params(("id" = i64, Path)),
    request_body(description = "JPEG, PNG or WebP, at most 10 MiB",
        content(("image/jpeg"), ("image/png"), ("image/webp"))),
    responses((status = 204, description = "Portrait saved"), (status = 422, description = "Invalid image"))
)]
pub(crate) async fn upload(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    authors::image(&state.db, id).await?;
    let dir = state.data_dir.join(DIR);
    let file = tokio::task::spawn_blocking(move || {
        let jpeg = playlist::normalize(&body)?;
        save(&dir, &jpeg).map_err(|e| Error::Internal(e.to_string()))
    })
    .await
    .map_err(ApiError::internal)?
    .map_err(|e| match e {
        Error::Internal(cause) => ApiError::internal(cause),
        e => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_image",
            format!("not an image melodico takes (JPEG, PNG or WebP): {e}"),
        ),
    })?;
    replace(&state, id, Some(&file)).await
}

#[utoipa::path(
    delete, path = "/api/audiobooks/authors/{id}/image", operation_id = "audiobooks_author_remove_image",
    tag = "audiobooks", params(("id" = i64, Path)),
    responses((status = 204, description = "Portrait removed"))
)]
pub(crate) async fn remove(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    replace(&state, id, None).await
}

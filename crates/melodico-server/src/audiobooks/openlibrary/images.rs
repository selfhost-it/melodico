use super::openlibrary_error;
use crate::{AppState, error::ApiError, images};
use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    response::Response,
};
use melodico_core::metrics::caches::Cache;
use melodico_core::{
    books::{
        import::{Cover, Image},
        model::Author,
    },
    library,
};
use melodico_media::images as media;
use melodico_providers::openlibrary::{Archive, Error, Fetch};
use melodico_scanner::covers;
use std::{io::Read, path::PathBuf};

/// Large Open Library image scaled to the requested WebP size.
#[utoipa::path(get,path="/api/openlibrary/covers/{id}",operation_id="openlibrary_cover",
    tag="audiobooks",params(("id"=i64,Path),("size"=u32,Query,description="64, 128, 256, 512 or 1024")),
    responses((status=200,content_type="image/webp"),(status=304,description="Not modified")))]
pub(crate) async fn cover(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<images::Params>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let id = id
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or(library::Error::NotFound)?;
    let size = images::size(&params)?;
    state
        .openlibrary
        .client
        .check_enabled()
        .await
        .map_err(openlibrary_error)?;
    let file = state
        .openlibrary
        .cover(id)
        .await
        .map_err(openlibrary_error)?
        .ok_or(library::Error::NotFound)?;
    let hash = images::hash_file(file.clone())
        .await
        .map_err(ApiError::internal)?;
    images::respond(
        &state,
        Cache::BookCover,
        &hash,
        size,
        true,
        &headers,
        move || std::fs::read(file),
    )
    .await
}

pub(super) async fn book_cover(result: Result<Option<PathBuf>, Error>) -> Option<Cover> {
    let path = match result {
        Ok(path) => path?,
        Err(e) => {
            tracing::warn!(error=%e,"Open Library image unavailable");
            return None;
        }
    };
    let image = tokio::task::spawn_blocking(move || {
        let reference = path.file_stem()?.to_str()?.to_owned();
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .ok()?
            .take(covers::MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > covers::MAX_BYTES {
            return None;
        }
        let cover = covers::found("openlibrary", &reference, Ok(bytes))?;
        Some(Cover {
            reference,
            hash: cover.hash?,
            dominant_color: cover.color?,
        })
    })
    .await
    .ok()
    .flatten();
    if image.is_none() {
        tracing::warn!("cannot read Open Library image");
    }
    image
}

pub(super) async fn author_photo(
    archive: &Archive,
    author: &Author,
    fetch: Fetch,
) -> Result<Option<Image>, Error> {
    archive
        .author_photo(author, fetch, |path, bytes| {
            let _permit = media::permit();
            media::decode(bytes).ok()?;
            Some(Image {
                reference: path.file_stem()?.to_str()?.to_owned(),
                hash: covers::hash(bytes),
            })
        })
        .await
        .inspect_err(|e| tracing::warn!(error=%e,"Open Library author photo unavailable"))
}

//! HTTP conditional requests can finish before any server cache lookup.
use std::io;

use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG, IF_NONE_MATCH};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use melodico_core::metrics::caches::Cache;
use melodico_media::images::{Error, Format};

use super::{ApiError, AppState, IMMUTABLE, no_cover};

/// The image of `hash` at `size` as a WebP, with its `ETag`: `immutable` when `v` names the
/// version of the image, 304 when the client has it. `load` reads the source if the cache lacks the image.
pub(crate) async fn respond(
    state: &AppState,
    kind: Cache,
    hash: &str,
    size: u32,
    immutable: bool,
    headers: &HeaderMap,
    load: impl FnOnce() -> io::Result<Vec<u8>> + Send + 'static,
) -> Result<Response, ApiError> {
    let etag = format!("\"{hash}-{size}\"");
    let cache = if immutable { IMMUTABLE } else { "no-cache" };
    if fresh(headers, &etag) {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [(ETAG, etag.as_str()), (CACHE_CONTROL, cache)],
        )
            .into_response());
    }
    let image = match state
        .images
        .get_for(kind, hash, size, Format::WebP, load)
        .await
    {
        Ok(image) => image,
        Err(Error::Internal(e)) => return Err(ApiError::internal(e)),
        Err(e) => {
            tracing::warn!(hash, error = %e, "no image for a cover");
            return Err(no_cover());
        }
    };
    Ok((
        [
            (CONTENT_TYPE, Format::WebP.content_type()),
            (ETAG, etag.as_str()),
            (CACHE_CONTROL, cache),
        ],
        image,
    )
        .into_response())
}

/// Whether `If-None-Match` names `etag`: the client has the image already.
pub(crate) fn fresh(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get_all(IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(|tag| tag.trim().trim_start_matches("W/"))
        .any(|tag| tag == etag || tag == "*")
}

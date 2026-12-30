//! The images of the library: `GET /api/images/album/{id}`, of the artists:
//! `GET /api/images/artist/{id}`, and of the playlists: `GET /api/images/playlist/{id}`.
//! See docs/images.md.

use std::io;
use std::path::PathBuf;

use axum::extract::{Path, Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG, IF_NONE_MATCH};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use melodico_core::library::artists;
use melodico_core::playlists::{self, CoverFile};
use melodico_media::images::{Error, Format, SIZES};
use melodico_scanner::covers::{self, Saved};
use serde::Deserialize;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::library::deezer::deezer_error;

/// The folder of the playlist covers in `data_dir`.
pub(crate) const COVERS_DIR: &str = "playlists/covers";

/// For a URL with the hash of the image: its content never changes. Private: the images need a
/// session, so a shared cache must not keep them.
const IMMUTABLE: &str = "private, max-age=31536000, immutable";

#[derive(Deserialize)]
pub(crate) struct Params {
    size: Option<String>,
    /// The hash of the cover the client knows: with the current one, the response is immutable.
    pub(crate) v: Option<String>,
}

/// `GET /api/images/album/{id}?size=…&v=…`: the cover of an album as a WebP whose longest side is
/// at most `size` (64, 128, 256, 512 or 1024). 404 without a cover; the web app shows a placeholder.
#[utoipa::path(
    get,
    path = "/api/images/album/{id}",
    operation_id = "images_album",
    tag = "library",
    params(
        ("id" = i64, Path),
        ("size" = u32, Query, description = "The longest side: 64, 128, 256, 512 or 1024"),
        ("v" = Option<String>, Query, description = "The cover hash: the response is immutable"),
    ),
    responses(
        (status = 200, description = "The cover, WebP", content_type = "image/webp"),
        (status = 304, description = "Not modified: If-None-Match names the ETag"),
    )
)]
pub(crate) async fn album(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(params): Query<Params>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let size = size(&params)?;
    let saved = covers::album(&state.db, id)
        .await
        .map_err(ApiError::internal)?;
    let Some(Saved {
        folder,
        source,
        reference: Some(reference),
        hash: Some(hash),
    }) = saved
    else {
        return Err(no_cover());
    };
    let immutable = params.v.as_deref() == Some(hash.as_str());
    let load = loader(&state, folder, source, reference, hash.clone());
    respond(&state, &hash, size, immutable, &headers, load).await
}

/// `GET /api/images/playlist/{id}?size=…&v=…`: the cover of a playlist the user sees, as
/// for an album. 404 while it has none; the web app shows a placeholder.
#[utoipa::path(
    get,
    path = "/api/images/playlist/{id}",
    operation_id = "images_playlist",
    tag = "playlists",
    params(
        ("id" = i64, Path),
        ("size" = u32, Query, description = "The longest side: 64, 128, 256, 512 or 1024"),
        ("v" = Option<String>, Query, description = "The cover hash: the response is immutable"),
    ),
    responses(
        (status = 200, description = "The cover, WebP", content_type = "image/webp"),
        (status = 304, description = "Not modified: If-None-Match names the ETag"),
    )
)]
pub(crate) async fn playlist(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(params): Query<Params>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let size = size(&params)?;
    let cover = playlists::cover(&state.db, user.user_id, id).await?;
    let Some(CoverFile { reference, hash }) = cover else {
        return Err(no_cover());
    };
    let path = cover_path(&state.data_dir, &reference).ok_or_else(no_cover)?;
    let immutable = params.v.as_deref() == Some(hash.as_str());
    respond(&state, &hash, size, immutable, &headers, move || {
        std::fs::read(path)
    })
    .await
}

/// `GET /api/images/artist/{id}?size=…&v=…`: the picture of an artist, as for an album,
/// using the artist’s `image` value for `v`. Both archived and local portraits work offline.
/// Without a portrait the server returns 404 and the web app shows initials.
#[utoipa::path(
    get,
    path = "/api/images/artist/{id}",
    operation_id = "images_artist",
    tag = "library",
    params(
        ("id" = i64, Path),
        ("size" = u32, Query, description = "The longest side: 64, 128, 256, 512 or 1024"),
        ("v" = Option<String>, Query, description = "The image of the artist: the response is immutable"),
    ),
    responses(
        (status = 200, description = "The picture, WebP", content_type = "image/webp"),
        (status = 304, description = "Not modified: If-None-Match names the ETag"),
    )
)]
pub(crate) async fn artist(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(params): Query<Params>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let size = size(&params)?;
    let picture = artist_picture(&state, id)
        .await
        .map_err(ApiError::internal)?;
    let Some((reference, hash, load)) = picture else {
        return Err(no_cover());
    };
    let immutable = params.v.as_deref() == Some(reference.as_str());
    respond(&state, &hash, size, immutable, &headers, load).await
}

type Picture = (
    String,
    String,
    Box<dyn FnOnce() -> io::Result<Vec<u8>> + Send>,
);

/// Shared by the REST and Subsonic endpoints. Local pictures never contact a provider.
pub(crate) async fn artist_picture(state: &AppState, id: i64) -> Result<Option<Picture>, String> {
    use melodico_scanner::artists::portraits;
    let Some(image) = artists::image_ref(&state.db, id)
        .await
        .map_err(|e| format!("{e:?}"))?
    else {
        return Ok(None);
    };
    let hash = if let Some(hash) = image.strip_prefix("local-") {
        hash.to_owned()
    } else if !image.is_empty() && image.bytes().all(|b| b.is_ascii_digit()) {
        let path = state.data_dir.join(format!("deezer/artists/{image}.jpg"));
        match hash_file(path.clone()).await {
            Ok(hash) => return Ok(Some((image, hash, Box::new(move || std::fs::read(path))))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
        let Some(hash) = portraits::archive_hash(&state.db, id, &image)
            .await
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        hash
    } else {
        return Ok(None);
    };
    let Some(root) = state.music_dir.clone() else {
        return Ok(None);
    };
    let folders = portraits::locations(&state.db, id, &hash)
        .await
        .map_err(|e| e.to_string())?;
    if folders.is_empty() {
        return Ok(None);
    }
    Ok(Some((
        image,
        hash.clone(),
        Box::new(move || portraits::local(&root, &folders, &hash)),
    )))
}

/// [`covers::hash_file`] off the async threads. The image itself is read only in its turn, by the
/// `load` of the image service.
pub(crate) async fn hash_file(path: PathBuf) -> io::Result<String> {
    tokio::task::spawn_blocking(move || covers::hash_file(&path)).await?
}

/// `GET /api/deezer/albums/{id}/cover?size=…`: the cover of an album that a Deezer search found,
/// as for an album of the library. The archive downloads it once; an album that no search
/// read is not asked of Deezer: 404, as for an album without a cover.
#[utoipa::path(
    get,
    path = "/api/deezer/albums/{id}/cover",
    operation_id = "images_deezer_album",
    tag = "library",
    params(
        ("id" = u64, Path, description = "The Deezer id of the album"),
        ("size" = u32, Query, description = "The longest side: 64, 128, 256, 512 or 1024"),
    ),
    responses((status = 200, description = "The cover, WebP", content_type = "image/webp"))
)]
pub(crate) async fn deezer_album(
    State(state): State<AppState>,
    Path(id): Path<u64>,
    Query(params): Query<Params>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let size = size(&params)?;
    let Some((album, _)) = state.deezer.saved_album(id).await else {
        return Err(no_cover());
    };
    let file = state.deezer.cover(&album).await.map_err(deezer_error)?;
    let file = file.ok_or_else(no_cover)?;
    let hash = hash_file(file.clone()).await.map_err(ApiError::internal)?;
    // The archive never changes a saved cover.
    respond(&state, &hash, size, true, &headers, move || {
        std::fs::read(file)
    })
    .await
}

/// `GET /api/deezer/artists/{id}/picture?size=…`: the picture of an artist that a Deezer search
/// found ("Cerca immagine"), as for an album found. An artist that no search read is not
/// asked of Deezer: 404, as for an artist without a picture.
#[utoipa::path(
    get,
    path = "/api/deezer/artists/{id}/picture",
    operation_id = "images_deezer_artist",
    tag = "library",
    params(
        ("id" = u64, Path, description = "The Deezer id of the artist"),
        ("size" = u32, Query, description = "The longest side: 64, 128, 256, 512 or 1024"),
    ),
    responses((status = 200, description = "The picture, WebP", content_type = "image/webp"))
)]
pub(crate) async fn deezer_artist(
    State(state): State<AppState>,
    Path(id): Path<u64>,
    Query(params): Query<Params>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let size = size(&params)?;
    let artist = state.deezer.saved_artist(id).await.ok_or_else(no_cover)?;
    let file = state.deezer.picture(&artist).await.map_err(deezer_error)?;
    let file = file.ok_or_else(no_cover)?;
    let hash = hash_file(file.clone()).await.map_err(ApiError::internal)?;
    respond(&state, &hash, size, true, &headers, move || {
        std::fs::read(file)
    })
    .await
}

fn no_cover() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "no cover")
}

/// The `size` asked for: one of [`SIZES`], else 400.
pub(crate) fn size(params: &Params) -> Result<u32, ApiError> {
    params
        .size
        .as_deref()
        .and_then(|s| s.parse().ok())
        .filter(|s| SIZES.contains(s))
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                "bad_request",
                "size is one of 64, 128, 256, 512, 1024",
            )
        })
}

/// The image of `hash` at `size` as a WebP, with its `ETag`: `immutable` when `v` names the
/// version of the image, 304 when the client has it. `load` reads the source if the cache lacks the image.
pub(crate) async fn respond(
    state: &AppState,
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
    let image = match state.images.get(hash, size, Format::WebP, load).await {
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

/// The path of the playlist cover `reference` in `data_dir`: `None` for a name that is not
/// `<hex>.jpg`, so the path stays in its folder.
pub(crate) fn cover_path(data_dir: &std::path::Path, reference: &str) -> Option<PathBuf> {
    let stem = reference.strip_suffix(".jpg")?;
    let hex = !stem.is_empty() && stem.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    hex.then(|| data_dir.join(COVERS_DIR).join(reference))
}

/// What reads the cover of `source` and `reference` (`albums.cover_source`, `cover_ref`) for the
/// image service, which keys it on `hash`. The web app and the apps (`crate::subsonic`) share it.
pub(crate) fn loader(
    state: &AppState,
    folder: String,
    source: String,
    reference: String,
    hash: String,
) -> impl FnOnce() -> io::Result<Vec<u8>> + Send + 'static {
    let (music_dir, data_dir) = (state.music_dir.clone(), state.data_dir.clone());
    move || {
        let read =
            |kind: &str, path: &str| read_cover(music_dir.as_deref(), &data_dir, kind, path, &hash);
        let original = read(&source, &reference);
        if original.is_err() && source == "deezer" {
            // A database restore can retain the import without its archive.
            // Never cache different personal art under the selected image's hash.
            let local = if folder.is_empty() {
                "cover.jpg".to_owned()
            } else {
                format!("{folder}/cover.jpg")
            };
            return read("folder", &local);
        }
        original
    }
}

/// The cover of an album of `source`, `reference` and `hash` (`albums.cover_source`, `cover_ref`,
/// `cover_hash`), as the scan saw it. The collages of the playlists read it too.
pub(crate) fn read_cover(
    music_dir: Option<&std::path::Path>,
    data_dir: &std::path::Path,
    source: &str,
    reference: &str,
    hash: &str,
) -> io::Result<Vec<u8>> {
    let bytes = covers::read(music_dir, &data_dir.join("deezer"), source, reference)?;
    // A file changed since the scan is not the image of the hash: it is not cached under it.
    if covers::hash(&bytes) != hash {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "the cover changed since the scan",
        ));
    }
    Ok(bytes)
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

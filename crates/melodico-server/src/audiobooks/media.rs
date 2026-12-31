//! Authorized book media. Pin the source before giving it to the player or image decoder.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, Method},
    response::Response,
};
use melodico_core::metrics::caches::Cache;
use melodico_core::metrics::{book_media::FailureKind, metrics};
use melodico_core::{audiobooks, library::Error};
use melodico_media::{policy::Source, transcode::Input};
use melodico_scanner::{covers, tags};
use rustix::fs::{Mode, OFlags, openat};
use std::{
    fs::File,
    io::{self, Read},
    path::{Component, Path as FsPath, PathBuf},
};

use crate::{
    AppState,
    auth::CurrentUser,
    error::ApiError,
    images,
    library::{
        stream::{self, Audio, Play},
        transcode::Ask,
    },
};

/// Walk by directory descriptor, never following a symlink, including at the last component.
pub(super) async fn open(state: &AppState, path: impl Into<PathBuf>) -> Result<File, ApiError> {
    let root = state.audiobooks_dir.clone().ok_or(Error::NotFound)?;
    open_beneath(root, path.into()).await
}

async fn open_beneath(root: PathBuf, path: PathBuf) -> Result<File, ApiError> {
    tokio::task::spawn_blocking(move || {
        let mut file = File::open(root).ok()?;
        let mut parts = path.components().peekable();
        while let Some(part) = parts.next() {
            let Component::Normal(name) = part else {
                return None;
            };
            let mut flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
            if parts.peek().is_some() {
                flags |= OFlags::DIRECTORY;
            }
            file = openat(&file, name, flags, Mode::empty()).ok()?.into();
        }
        file.metadata().ok()?.is_file().then_some(file)
    })
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| Error::NotFound.into())
}

/// Container and fallback codec for files without a scanned codec.
pub(crate) fn format(path: &str) -> (&'static str, &'static str) {
    let ext = FsPath::new(path)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    match ext.to_ascii_lowercase().as_str() {
        "m4b" | "m4a" | "mp4" => ("mp4", "aac"),
        "opus" => ("ogg", "opus"),
        "oga" | "ogg" => ("ogg", "vorbis"),
        "wav" => ("wav", "pcm"),
        "aiff" | "aif" => ("aiff", "pcm"),
        "wv" => ("wv", "wavpack"),
        "mp3" => ("mp3", "mp3"),
        "flac" => ("flac", "flac"),
        "aac" => ("aac", "aac"),
        "ape" => ("ape", "ape"),
        _ => ("", ""),
    }
}

/// Seek originals with byte ranges. For transcoding, offset is in seconds from the start of this file.
#[utoipa::path(
    get, path = "/api/audiobooks/{id}/files/{file_id}/stream",
    operation_id = "audiobooks_stream", tag = "audiobooks",
    params(("id" = i64, Path), ("file_id" = i64, Path), Ask),
    responses(
        (status = 200, content(("audio/*"))),
        (status = 206, content(("audio/*"))),
        (status = 304, description = "Not modified"),
        (status = 416, description = "Invalid range"),
        (status = 503, description = "Transcoder busy or unavailable")
    )
)]
pub(crate) async fn stream(
    State(state): State<AppState>,
    viewer: CurrentUser,
    method: Method,
    Path((id, file)): Path<(i64, i64)>,
    Query(ask): Query<Ask>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    play(
        &state,
        &viewer,
        Some(id),
        file,
        Play::web(&ask, &method),
        &headers,
    )
    .await
}

pub(super) fn selection(error: &Error) {
    metrics().book_failure(if matches!(error, Error::NotFound) {
        FailureKind::Missing
    } else {
        FailureKind::Other
    });
}

pub(super) async fn open_audio(
    state: &AppState,
    path: impl Into<PathBuf>,
) -> Result<File, ApiError> {
    open(state, path)
        .await
        .inspect_err(|_| metrics().book_failure(FailureKind::Unreadable))
}

pub(crate) async fn play(
    state: &AppState,
    viewer: &CurrentUser,
    book: Option<i64>,
    id: i64,
    asked: Play,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    let (path, duration, scanned) = audiobooks::file(&state.db, book, id)
        .await
        .inspect_err(selection)?;
    let (container, fallback) = format(&path);
    let codec = scanned.as_deref().unwrap_or(fallback);
    let source = Source {
        codec,
        bitrate: None,
        lossless: tags::is_lossless(codec),
    };
    let file = open_audio(state, path).await?;
    stream::serve(
        state,
        viewer,
        Audio {
            medium: melodico_core::metrics::delivery::File::Audiobook,
            input: Input::Open(file),
            source,
            container,
            duration,
        },
        asked,
        headers,
    )
    .await
    .inspect_err(|error| {
        if error.status == axum::http::StatusCode::UNPROCESSABLE_ENTITY {
            metrics().book_failure(FailureKind::InvalidOffset);
        }
    })
}

pub(crate) async fn image(
    state: &AppState,
    id: i64,
) -> Result<
    (
        String,
        impl FnOnce() -> io::Result<Vec<u8>> + Send + 'static,
    ),
    ApiError,
> {
    let (source, path, hash) = audiobooks::cover(&state.db, id).await?;
    let file = if source == "openlibrary" {
        if path.is_empty() || !path.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::NotFound.into());
        }
        open_beneath(
            state.data_dir.clone(),
            format!("openlibrary/covers/{path}.jpg").into(),
        )
        .await?
    } else {
        open(state, path).await?
    };
    let expected = hash.clone();
    Ok((hash, move || {
        let missing = || io::Error::from(io::ErrorKind::NotFound);
        let bytes = if source == "embedded" {
            covers::embedded_from(file).ok_or_else(missing)?
        } else {
            let mut bytes = Vec::new();
            file.take(covers::MAX_BYTES + 1).read_to_end(&mut bytes)?;
            bytes
        };
        if bytes.len() as u64 > covers::MAX_BYTES || covers::hash(&bytes) != expected {
            return Err(missing());
        }
        Ok(bytes)
    }))
}

/// WebP cover with the same sizes as the music library.
#[utoipa::path(
    get, path = "/api/audiobooks/{id}/cover", operation_id = "audiobooks_cover", tag = "audiobooks",
    params(("id" = i64, Path), ("size" = u32, Query, description = "64, 128, 256, 512 or 1024")),
    responses((status = 200, content_type = "image/webp"), (status = 304, description = "Not modified"))
)]
pub(crate) async fn cover(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(params): Query<images::Params>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let size = images::size(&params)?;
    let (hash, load) = image(&state, id).await?;
    images::respond(&state, Cache::BookCover, &hash, size, false, &headers, load).await
}

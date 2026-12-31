//! Downloads of the original files: a track as it is on disk, an album as a ZIP written
//! while it is sent. Both need the permission `download_originals`. See docs/streaming.md.

use crate::metrics::body;
use axum::http::Method;
use melodico_core::metrics::downloads::Download;
use std::io;

use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use melodico_core::library::tracks;
use melodico_core::metrics::metrics;
use melodico_media::download::{self, Entry};
use melodico_media::original::CHUNK;
use tokio_util::io::ReaderStream;

use super::stream;
use crate::AppState;
use crate::error::ApiError;

/// `GET /api/tracks/{id}/download`: the original file of the track, to save as `NN - Title.ext`.
/// It answers as the stream does, ranges included, so a download can resume.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}/download",
    operation_id = "tracks_download",
    tag = "library",
    params(("id" = i64, Path)),
    responses(
        (
            status = 200,
            description = "The whole file, as an attachment",
            content(("audio/*"), ("application/octet-stream"))
        ),
        (
            status = 206,
            description = "The part the Range asks for",
            content(("audio/*"), ("application/octet-stream"))
        ),
        (status = 304, description = "The client has this version"),
        (status = 416, description = "The range is outside the file")
    )
)]
pub(crate) async fn track(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    method: Method,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    track_file(&state, id, &headers, method == Method::HEAD).await
}

/// The original file of the track `id` as an attachment: see [`track`]. The web app and the apps
/// (`crate::subsonic`) share it.
pub(crate) async fn track_file(
    state: &AppState,
    id: i64,
    headers: &HeaderMap,
    head: bool,
) -> Result<Response, ApiError> {
    let track = tracks::file(&state.db, id).await?;
    let name = download::track_name(None, track.number, &track.title, &track.path);
    let mut response = stream::send(state, &track, headers).await?;
    response
        .headers_mut()
        .insert(CONTENT_DISPOSITION, attachment(&name));
    Ok(body::download(
        response,
        Download::Track,
        head,
        &state.stopping,
    ))
}

/// `GET /api/albums/{id}/download`: the present tracks of the album in a ZIP, as
/// `Artist - Album/NN - Title.ext`. The ZIP is written while it is sent, without temporary files;
/// an error or the shutdown of the server ends the answer with an error, so the client never keeps
/// a cut ZIP as whole.
#[utoipa::path(
    get,
    path = "/api/albums/{id}/download",
    operation_id = "albums_download",
    tag = "library",
    params(("id" = i64, Path)),
    responses((
        status = 200,
        description = "The ZIP of the album, as an attachment",
        content_type = "application/zip"
    ))
)]
pub(crate) async fn album(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    method: Method,
) -> Result<Response, ApiError> {
    album_zip(&state, id, method == Method::HEAD).await
}

/// The ZIP of the album `id`: see [`album`]. The web app and the apps (`crate::subsonic`) share
/// it.
pub(crate) async fn album_zip(state: &AppState, id: i64, head: bool) -> Result<Response, ApiError> {
    let album = tracks::album_files(&state.db, id).await?;
    let Some(root) = state.music_dir.clone() else {
        return Err(stream::not_found());
    };
    let folder = download::clean(&match &album.artist {
        Some(artist) => format!("{artist} - {}", album.title),
        None => album.title.clone(),
    });
    let first = album.tracks[0].disc;
    let discs = album.tracks.iter().any(|t| t.disc != first);
    let names = album
        .tracks
        .iter()
        .map(|t| download::track_name(discs.then_some(t.disc), t.number, &t.title, &t.path));
    let entries = album
        .tracks
        .iter()
        .zip(download::unique(names.collect()))
        .filter(|(t, _)| stream::inside(&t.path))
        .map(|(t, name)| Entry {
            name: format!("{folder}/{name}"),
            path: root.join(&t.path),
        })
        .collect();
    let response = zip_response(state, Archive::Album(id), &folder, move |writer| {
        download::zip(entries, writer)
    });
    Ok(body::download(
        response,
        Download::AlbumZip,
        head,
        &state.stopping,
    ))
}

pub(crate) enum Archive {
    Album(i64),
    Book(i64),
}

/// Stream an archive and propagate a late writer failure to the HTTP body.
pub(crate) fn zip_response<F>(
    state: &AppState,
    archive: Archive,
    folder: &str,
    write: impl FnOnce(tokio::io::DuplexStream) -> F,
) -> Response
where
    F: Future<Output = io::Result<()>> + Send + 'static,
{
    let (writer, reader) = tokio::io::duplex(CHUNK);
    let written = tokio::spawn(write(writer));
    let stopping = state.stopping.clone();
    let end = futures_util::stream::once(async move {
        // The answer has no length: only an error tells the client that the ZIP is cut.
        if stopping.is_cancelled() {
            return Err(io::Error::other("the server is stopping"));
        }
        let error = match written.await {
            Ok(Ok(())) => return Ok(Bytes::new()),
            Ok(Err(e)) => e,
            Err(e) => io::Error::other(e),
        };
        match archive {
            Archive::Album(id) => tracing::warn!(album = id, %error, "ZIP download stopped"),
            Archive::Book(id) => tracing::warn!(book = id, %error, "ZIP download stopped"),
        }
        Err(error)
    });
    let active = metrics().stream();
    let chunks = ReaderStream::with_capacity(reader, CHUNK)
        .take_until(state.stopping.clone().cancelled_owned())
        .chain(end)
        .map(move |chunk| {
            let _counted = &active;
            chunk
        });
    let headers = [
        (CONTENT_TYPE, HeaderValue::from_static("application/zip")),
        (CACHE_CONTROL, HeaderValue::from_static("private")),
        (CONTENT_DISPOSITION, attachment(&format!("{folder}.zip"))),
    ];
    (headers, Body::from_stream(chunks)).into_response()
}

/// The `Content-Disposition` of a file to save as `name`.
pub(crate) fn attachment(name: &str) -> HeaderValue {
    HeaderValue::from_str(&download::attachment(name)).expect("an ASCII header")
}

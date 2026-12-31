//! `GET /api/tracks/{id}/stream`: the original file of a track, with `Range` so the
//! player can seek, or its transcode (`transcode`), as the quality policy decides. See
//! docs/streaming.md.

use std::path::{Component, Path as FsPath, PathBuf};

use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG, IF_NONE_MATCH,
    IF_RANGE, LAST_MODIFIED, RANGE,
};
use axum::http::{HeaderMap, HeaderName, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use melodico_core::library::tracks::{self, TrackFile};
use melodico_core::metrics::delivery::{Api, File, Playback};
use melodico_core::metrics::metrics;
use melodico_media::original::{self, Answer, CHUNK, Original};
use melodico_media::policy::{self, Request, Source, Stream};
use melodico_media::transcode::Input;
use tokio_util::io::ReaderStream;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::library::transcode::{self, Ask, DURATION, STREAM};

/// The track `id` as the quality policy decides from the user's maximum quality and the query.
/// The original file: 200, 206 for a `Range`, 304 for an `If-None-Match` of this version, 416
/// for a range outside the file. A transcode: 200, or 503 while every slot is taken. 503
/// `transcode_unavailable` when the user's maximum needs ffmpeg and there is none. A missing track
/// is 404, a disabled one plays. `X-Melodico-Stream` tells what plays, `X-Melodico-Duration` how long.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}/stream",
    operation_id = "tracks_stream",
    tag = "library",
    params(("id" = i64, Path), Ask),
    responses(
        (
            status = 200,
            description = "The whole file, with the type of its format (docs/streaming.md)",
            content(("audio/*"), ("application/octet-stream"))
        ),
        (
            status = 206,
            description = "The part the Range asks for",
            content(("audio/*"), ("application/octet-stream"))
        ),
        (status = 304, description = "The client has this version"),
        (status = 416, description = "The range is outside the file"),
        (
            status = 503,
            description = "Every transcode slot is taken (try again after Retry-After), or the user's maximum quality needs ffmpeg and there is none"
        )
    )
)]
pub(crate) async fn stream(
    State(state): State<AppState>,
    method: Method,
    viewer: CurrentUser,
    Path(id): Path<i64>,
    Query(ask): Query<Ask>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    play(&state, &viewer, id, Play::web(&ask, &method), &headers).await
}

impl Play {
    pub(crate) fn web(ask: &Ask, method: &Method) -> Self {
        Self {
            api: Api::Rest,
            request: ask.request(),
            unplayable: ask.unplayable(),
            offset: ask.offset,
            estimate: false,
            head: method == Method::HEAD,
        }
    }
}

/// What a client asks of the stream of a track.
pub(crate) struct Play {
    pub api: Api,
    /// What it asks for and supports, for the quality policy.
    pub request: Request,
    /// The formats it cannot decode (`policy::format`): those play as a transcode.
    pub unplayable: Vec<String>,
    /// Where a transcode starts, in seconds; the original file ignores it.
    pub offset: Option<f64>,
    /// Whether a transcode in MP3 has a `Content-Length`, estimated from its bit rate (Subsonic
    /// `estimateContentLength`).
    pub estimate: bool,
    /// A `HEAD` request: a transcode answers its headers without starting ffmpeg.
    pub head: bool,
}

/// The track `id` for `viewer`, as `asked` and `headers` ask for it: see [`stream`]. The web
/// player and the apps (`crate::subsonic`) share it.
pub(crate) async fn play(
    state: &AppState,
    viewer: &CurrentUser,
    id: i64,
    asked: Play,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    let track = tracks::file(&state.db, id).await?;
    let path = file_path(state, &track)?;
    let source = Source {
        codec: &track.codec,
        lossless: track.lossless,
        bitrate: track.bitrate,
    };
    serve(
        state,
        viewer,
        Audio {
            medium: File::Music,
            input: Input::Path(&path),
            source,
            container: &track.container,
            duration: track.duration_ms,
        },
        asked,
        headers,
    )
    .await
}

pub(crate) struct Audio<'a> {
    pub medium: File,
    pub input: Input<'a>,
    pub source: Source<'a>,
    pub container: &'a str,
    pub duration: i64,
}

pub(crate) async fn serve(
    state: &AppState,
    viewer: &CurrentUser,
    audio: Audio<'_>,
    asked: Play,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    let Audio {
        medium,
        input,
        source,
        container,
        duration,
    } = audio;
    let (max, transcoder) = (viewer.access.max_quality, state.transcoder.as_ref());
    let format = policy::format(source.codec, container);
    let request = Request {
        undecodable: asked.unplayable.iter().any(|name| name == format),
        ..asked.request
    };
    let decided = policy::decide(source, max, request, transcoder.is_some());
    let stream = decided.map_err(|reason| transcode::refused(reason, asked.head))?;
    if let (Stream::Transcode(profile), Some(transcoder)) = (stream, transcoder) {
        let offset = transcode::offset(asked.offset)?;
        if let Input::Path(path) = &input {
            match tokio::fs::metadata(path).await {
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(not_found()),
                Err(e) => return Err(ApiError::internal(format!("audio: {e}"))),
            }
        }
        let stopping = state.stopping.clone();
        let length = asked
            .estimate
            .then(|| transcode::estimate(profile, duration, offset))
            .flatten();
        if asked.head {
            // The headers without ffmpeg: the web player asks to seek, and must not wait for a slot.
            // The body has no size, as that of a GET: axum adds `Content-Length: 0` for an empty one.
            let body = Body::from_stream(futures_util::stream::empty::<std::io::Result<Bytes>>());
            return Ok(transcode::answer(profile, duration, length, body));
        }
        let response = transcode::send(
            (transcoder, viewer.user_id),
            input,
            profile,
            offset,
            duration,
            length,
            stopping,
        )
        .await?;
        return Ok(crate::metrics::body::file(
            response,
            Playback::Transcode(medium),
            &asked,
            headers,
            &state.stopping,
        ));
    }
    let response = original(state, input, container, duration, headers).await?;
    Ok(crate::metrics::body::file(
        response,
        Playback::Original(medium),
        &asked,
        headers,
        &state.stopping,
    ))
}

/// Where the file of `track` is: 404 without a music folder or for a path outside it.
fn file_path(state: &AppState, track: &TrackFile) -> Result<PathBuf, ApiError> {
    match (&state.music_dir, inside(&track.path)) {
        (Some(root), true) => Ok(root.join(&track.path)),
        _ => Err(not_found()),
    }
}

/// The original file of `track`, as `headers` ask for it.
pub(super) async fn send(
    state: &AppState,
    track: &TrackFile,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    let path = file_path(state, track)?;
    original(
        state,
        Input::Path(&path),
        &track.container,
        track.duration_ms,
        headers,
    )
    .await
}

pub(crate) async fn original(
    state: &AppState,
    input: Input<'_>,
    container: &str,
    duration: i64,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    let opened = match input {
        Input::Path(path) => Original::open(path).await,
        Input::Open(file) => Original::from_file(tokio::fs::File::from_std(file)).await,
    };
    let file = match opened {
        Ok(file) => file,
        // The scan has not seen it go yet.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(not_found()),
        Err(e) => return Err(ApiError::internal(format!("audio: {e}"))),
    };
    let header = |name: HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
    let answer = file.answer(header(RANGE), header(IF_RANGE), header(IF_NONE_MATCH));
    let validators = [
        (STREAM, Stream::Original.name().to_owned()),
        (DURATION, transcode::seconds(duration)),
        (ETAG, file.etag.clone()),
        (LAST_MODIFIED, file.last_modified.clone()),
        (ACCEPT_RANGES, "bytes".to_owned()),
        // The policy can send this URL as a transcode at the next request: no reuse without asking.
        (CACHE_CONTROL, "private, no-cache".to_owned()),
    ];
    let (status, start, end) = match answer {
        Answer::NotModified => return Ok((StatusCode::NOT_MODIFIED, validators).into_response()),
        Answer::Unsatisfiable => {
            let error = ApiError::new(
                StatusCode::RANGE_NOT_SATISFIABLE,
                "range_not_satisfiable",
                "the range is outside the file",
            );
            let range = [(CONTENT_RANGE, format!("bytes */{}", file.len))];
            return Ok((range, error).into_response());
        }
        // An empty file has no last byte: `end` is then never read.
        Answer::Whole => (StatusCode::OK, 0, file.len.saturating_sub(1)),
        Answer::Part { start, end } => (StatusCode::PARTIAL_CONTENT, start, end),
    };
    let (total, length) = (file.len, (end + 1 - start).min(file.len));
    let kind = original::content_type(container);
    let reader = file
        .read(start, length)
        .await
        .map_err(|e| ApiError::internal(format!("audio: {e}")))?;
    let active = metrics().stream();
    let chunks = ReaderStream::with_capacity(reader, CHUNK)
        .map(move |chunk| {
            let _counted = &active;
            chunk
        })
        .take_until(state.stopping.clone().cancelled_owned());
    let mut response = (status, validators, Body::from_stream(chunks)).into_response();
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, kind.parse().expect("a media type"));
    headers.insert(CONTENT_LENGTH, length.into());
    if status == StatusCode::PARTIAL_CONTENT {
        let range = format!("bytes {start}-{end}/{total}");
        headers.insert(CONTENT_RANGE, range.parse().expect("digits"));
    }
    Ok(response)
}

/// The scan writes paths inside the music folder: never absolute, never `..`.
pub(super) fn inside(path: &str) -> bool {
    FsPath::new(path)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
}

pub(super) fn not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such track")
}

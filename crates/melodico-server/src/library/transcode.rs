//! The transcoded stream of a track: `quality` and `opus` of
//! `GET /api/tracks/{id}/stream` are what the web player asks for and supports, and the quality
//! policy decides the profile from them; `offset` is where it starts. See
//! docs/streaming.md.

use std::io;

use axum::body::{Body, Bytes};
use axum::http::header::{ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, RETRY_AFTER};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{Stream, StreamExt, stream};
use melodico_core::access;
use melodico_core::metrics::metrics;
use melodico_media::original::CHUNK;
use melodico_media::policy::{Refusal, Request};
use melodico_media::transcode::{Container, Input, Profile, Refused, Transcoder};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use crate::error::ApiError;

/// The duration of the whole track, in seconds.
pub(crate) const DURATION: HeaderName = HeaderName::from_static("x-melodico-duration");
/// What the track plays as: `original`, `mp3_320`, `mp3_128` or `opus_128`.
pub(crate) const STREAM: HeaderName = HeaderName::from_static("x-melodico-stream");
/// When a client refused for lack of a slot may try again, in seconds.
const RETRY: &str = "5";

/// What the client asks of the stream.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Ask {
    /// The highest quality the player wants: `auto` (the default: the user's maximum), `original`,
    /// `320` or `128`. It can only lower the user's maximum quality; the server decides.
    #[param(inline)]
    quality: Option<Quality>,
    /// The container of Opus the player plays (`canPlayType`): `ogg`, `webm` (Safari) or `none`
    /// (the default).
    #[param(inline)]
    opus: Option<Opus>,
    /// Where a transcode starts, in seconds, 0 or more: a transcode has no ranges, so the player
    /// seeks with it. The original file ignores it. Not a number at all: 400 `bad_request`.
    pub(crate) offset: Option<f64>,
    /// The formats the player cannot decode, comma-separated, such as `alac,aiff,wavpack,ape`
    /// (`canPlayType`): a file in one of them plays as a transcode. The names are those of
    /// `melodico_media::policy::format`; others are ignored.
    unplayable: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, utoipa::ToSchema)]
pub(crate) enum Quality {
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "original")]
    Original,
    #[serde(rename = "320")]
    Kbps320,
    #[serde(rename = "128")]
    Kbps128,
}

#[derive(Clone, Copy, Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Opus {
    Ogg,
    Webm,
    None,
}

impl Ask {
    /// The formats the player cannot decode.
    pub(crate) fn unplayable(&self) -> Vec<String> {
        self.unplayable
            .iter()
            .flat_map(|list| list.split(','))
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect()
    }

    /// What the player asks for and supports, for the quality policy.
    pub(crate) fn request(&self) -> Request {
        let quality = match self.quality {
            None | Some(Quality::Auto) => None,
            Some(Quality::Original) => Some(access::Quality::Original),
            Some(Quality::Kbps320) => Some(access::Quality::Kbps320),
            Some(Quality::Kbps128) => Some(access::Quality::Kbps128),
        };
        let opus = match self.opus {
            Some(Opus::Ogg) => Some(Container::Ogg),
            Some(Opus::Webm) => Some(Container::Webm),
            Some(Opus::None) | None => None,
        };
        Request {
            quality,
            opus,
            ..Request::default()
        }
    }
}

/// Why the track cannot play for this user: 503 `transcode_unavailable` when their maximum quality
/// needs ffmpeg and the server has none; 403 `forbidden` for a raw file above it (Subsonic).
pub(crate) fn refused(refusal: Refusal, head: bool) -> ApiError {
    match refusal {
        Refusal::NoTranscoding => {
            if !head {
                metrics().transcode_unavailable();
            }
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "transcode_unavailable",
                "your maximum quality needs a transcode, and the server cannot transcode (no ffmpeg)",
            )
        }
        Refusal::RawNeedsOriginal => ApiError::new(
            StatusCode::FORBIDDEN,
            "forbidden",
            "the original file is above your maximum quality",
        ),
    }
}

/// The offset of a transcode: 422 `invalid_request` unless it is finite and 0 or more.
pub(crate) fn offset(offset: Option<f64>) -> Result<f64, ApiError> {
    match offset.unwrap_or(0.0) {
        offset if offset.is_finite() && offset >= 0.0 => Ok(offset),
        _ => Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
            "offset must be a number of seconds, 0 or more",
        )),
    }
}

/// `file` transcoded in `profile` by `transcoder` for `user`, until the client leaves, ffmpeg ends
/// or the server stops; 503 with `Retry-After` while every slot, or every slot of the user, is taken. It starts at `offset` seconds; `X-Melodico-Duration`
/// gives the duration of the whole track, `duration_ms`, which the stream cannot tell. With a
/// `length`, the answer has that `Content-Length` and exactly that many bytes ([`exactly`]).
pub(crate) async fn send(
    (transcoder, user): (&Transcoder, i64),
    file: Input<'_>,
    profile: Profile,
    offset: f64,
    duration_ms: i64,
    length: Option<u64>,
    stopping: CancellationToken,
) -> Result<Response, ApiError> {
    let chunks = match transcoder
        .playback(user, file, profile, offset, stopping.clone())
        .await
    {
        Ok(chunks) => chunks,
        Err(Refused::Busy) => {
            let error = ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "transcode_busy",
                "too many tracks are being transcoded: try again shortly",
            );
            return Ok(([(RETRY_AFTER, RETRY)], error).into_response());
        }
        Err(Refused::Spawn(e)) => return Err(ApiError::internal(format!("ffmpeg: {e}"))),
    };
    let active = (metrics().stream(), metrics().transcode());
    let chunks = chunks.map(move |chunk| {
        let _counted = &active;
        chunk
    });
    // Cut after the padding: a server that stops ends the answer short, not with zeros.
    let body = match length {
        Some(length) => Body::from_stream(until(stopping, exactly(chunks, length))),
        None => Body::from_stream(until(stopping, chunks)),
    };
    Ok(answer(profile, duration_ms, length, body))
}

/// `chunks` until `stopping`, then an error: without a length, a plain end would tell the client that
/// the track is over.
fn until<S>(
    stopping: CancellationToken,
    chunks: S,
) -> impl Stream<Item = io::Result<Bytes>> + Send + 'static
where
    S: Stream<Item = io::Result<Bytes>> + Send + 'static,
{
    let stopped = stopping.clone();
    let end = stream::once(async move {
        if stopped.is_cancelled() {
            return Err(io::Error::other("the server is stopping"));
        }
        Ok(Bytes::new())
    });
    chunks.take_until(stopping.cancelled_owned()).chain(end)
}

/// The answer of a transcode in `profile` of a track of `duration_ms`, with `body` and, given a
/// `length`, that `Content-Length`.
pub(crate) fn answer(
    profile: Profile,
    duration_ms: i64,
    length: Option<u64>,
    body: Body,
) -> Response {
    let headers = [
        (STREAM, profile.name()),
        (CONTENT_TYPE, profile.content_type()),
        (ACCEPT_RANGES, "none"),
        (CACHE_CONTROL, "no-store"),
    ];
    let duration = HeaderValue::try_from(seconds(duration_ms)).expect("digits");
    let mut response = (headers, body).into_response();
    response.headers_mut().insert(DURATION, duration);
    if let Some(length) = length {
        response.headers_mut().insert(CONTENT_LENGTH, length.into());
    }
    response
}

/// The length of a transcode in `profile` of a track of `duration_ms` from `offset` seconds, for
/// Subsonic `estimateContentLength`: in MP3 as its bit rate tells it and half a second more, since the
/// encoder starts a little late; none in Opus, whose bit rate goes far from the nominal one.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a duration in ms and a length in bytes are far below 2^52; the length is 0 or more"
)]
pub(crate) fn estimate(profile: Profile, duration_ms: i64, offset: f64) -> Option<u64> {
    let kbps = match profile {
        Profile::Mp3_320 => 320.0,
        Profile::Mp3_128 => 128.0,
        Profile::Opus128(_) => return None,
    };
    let left = duration_ms as f64 / 1000.0 - offset;
    let seconds = if left > 0.0 { left + 0.5 } else { 0.0 };
    // 1 kbit/s is 125 bytes a second.
    Some((seconds * kbps * 125.0).round() as u64)
}

/// `chunks` cut or padded with zeros to exactly `length` bytes, the `Content-Length` of an
/// estimated transcode: a transcode never has the length its bit rate tells. Players skip the zeros
/// as they look for the next frame. An error ends the stream at once.
pub(crate) fn exactly<S>(chunks: S, length: u64) -> impl Stream<Item = io::Result<Bytes>> + Send
where
    S: Stream<Item = io::Result<Bytes>> + Send + 'static,
{
    // Fused: polled again after its end, it ends again.
    let state = (Box::pin(chunks.fuse()), length);
    stream::unfold(state, |(mut chunks, left)| async move {
        if left == 0 {
            return None;
        }
        let chunk = match chunks.next().await {
            Some(Ok(chunk)) => {
                let keep = usize::try_from(left).map_or(chunk.len(), |left| chunk.len().min(left));
                chunk.slice(..keep)
            }
            Some(Err(e)) => return Some((Err(e), (chunks, 0))),
            None => Bytes::from(vec![
                0;
                usize::try_from(left)
                    .map_or(CHUNK, |left| left.min(CHUNK))
            ]),
        };
        let left = left - chunk.len() as u64;
        Some((Ok(chunk), (chunks, left)))
    })
}

/// `ms` as seconds with three decimals: `540.000`, the value of `X-Melodico-Duration`.
pub(crate) fn seconds(ms: i64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

#[cfg(test)]
mod tests;

//! Validate upstream headers and resolve playlist bodies before opening the relay.
use reqwest::header::{CONTENT_TYPE, HeaderMap};
use url::Url;

use super::{Answer, Decision, Error, playlist};

/// The type of an answer without parameters, in lower case; empty without one.
pub(super) fn kind(headers: &HeaderMap) -> String {
    let value = headers.get(CONTENT_TYPE);
    let value = value.and_then(|v| v.to_str().ok()).unwrap_or_default();
    value
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// The type to send to the listener: audio only, so a station cannot serve a page from the
/// server's origin. A stream without a type is sent as bytes, for the player to recognize.
/// Only the type checked is sent, never the station's header: browsers read the last type of a
/// list such as `audio/mpeg, text/html`.
pub(super) fn audio_type(headers: &HeaderMap) -> Result<String, Error> {
    let kind = kind(headers);
    if kind.is_empty() {
        return Ok("application/octet-stream".to_owned());
    }
    let audio = kind.strip_prefix("audio/").is_some_and(token);
    if !(audio || kind == "application/ogg") {
        return Err(Error::Failed(format!("{kind}: not audio")));
    }
    Ok(kind)
}

/// True for an HTTP token (RFC 9110): no comma, space or slash.
fn token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// The body of `response`, as text, if it holds at most `max` bytes.
pub(super) async fn read(
    response: &mut Answer,
    max: usize,
    outcome: &mut Decision,
) -> Result<String, Error> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| {
        *outcome = e.decision();
        Error::Failed(e.message)
    })? {
        body.extend_from_slice(&chunk);
        if body.len() > max {
            *outcome = Decision::InvalidSource;
            return Err(Error::Failed("a playlist too large".to_owned()));
        }
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

pub(super) fn resolve(base: &Url, text: &str, outcome: &mut Decision) -> Result<Url, Error> {
    playlist::first(Some(base), text).inspect_err(|e| {
        *outcome = if *e == Error::Hls {
            Decision::Unsupported
        } else {
            Decision::InvalidSource
        };
    })
}

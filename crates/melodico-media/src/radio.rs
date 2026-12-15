//! The radio stream proxy: every stream goes through the server, so the station never
//! sees the listener, HTTPS pages can play it, and the title on air comes from its ICY metadata.
//! A playlist (PLS, M3U) leads to its first stream; the audio reaches the listener without the
//! metadata. Connections go through the SSRF protection of [`crate::outbound`].

mod icy;
mod playlist;
mod shoutcast;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bytes::Bytes;
use reqwest::Response;
use reqwest::header::{CONTENT_TYPE, HeaderMap};
use url::Url;

use crate::outbound::Outbound;
use icy::Icy;
use shoutcast::Shoutcast;

/// The default of the setting `radio.max_streams`: streams played at once.
pub const MAX_STREAMS: usize = 20;

/// Why a station cannot be played.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// [`Streams::open`] has as many streams open as its limit.
    Busy,
    /// The station is an HLS stream, which melodico does not play.
    Hls,
    /// The station failed or answered with no audio.
    Failed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy => f.write_str("too many streams"),
            Self::Hls => f.write_str("an HLS stream: not played"),
            Self::Failed(reason) => f.write_str(reason),
        }
    }
}

/// The first stream of a playlist file (PLS or M3U) that a user uploads, as text: an absolute
/// `http` or `https` URL. [`Error::Hls`] for the M3U8 of an HLS stream.
pub fn first_stream(playlist: &str) -> Result<Url, Error> {
    if playlist.len() > playlist::MAX_BYTES {
        return Err(Error::Failed("a playlist too large".to_owned()));
    }
    playlist::first(None, playlist)
}

/// The streams of the stations, and how many are open.
pub struct Streams {
    /// For the stations of the catalog and of users: public addresses only.
    public: Outbound,
    /// For the personal stations of admins, which may use the local network.
    local: Outbound,
    open: Arc<AtomicUsize>,
}

impl Streams {
    pub fn new() -> Result<Self, String> {
        Ok(Self::with(Outbound::new(false)?, Outbound::new(true)?))
    }

    /// Streams through `public` and `local`.
    pub fn with(public: Outbound, local: Outbound) -> Self {
        Self {
            public,
            local,
            open: Arc::default(),
        }
    }

    /// The streams open now.
    pub fn open_now(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }

    /// Opens the stream at `url` (a stream, or a playlist that leads to one), unless `max`
    /// streams are open. Only public addresses, unless `local`: the station is a personal station
    /// of an admin. `on_title` gets the title on air each time it changes.
    pub async fn open(
        &self,
        url: &str,
        local: bool,
        max: usize,
        on_title: impl Fn(String) + Send + 'static,
    ) -> Result<Live, Error> {
        let permit = Permit::take(&self.open, max).ok_or(Error::Busy)?;
        let url = Url::parse(url.trim()).map_err(|e| Error::Failed(format!("{url}: {e}")))?;
        let outbound = if local { &self.local } else { &self.public };
        let mut response = request(outbound, &url).await?;
        if playlist::is_playlist(&url, &kind(response.headers())) {
            let text = read(&mut response, playlist::MAX_BYTES).await?;
            let stream = playlist::first(Some(&url), &text)?;
            response = request(outbound, &stream).await?;
            if playlist::is_playlist(&stream, &kind(response.headers())) {
                // An HLS stream behind a wrapper still gets its own error.
                let text = read(&mut response, playlist::MAX_BYTES).await?;
                playlist::first(Some(&stream), &text)?;
                return Err(Error::Failed("a playlist in a playlist".to_owned()));
            }
        }
        let content_type = audio_type(response.headers())?;
        let icy = response
            .headers()
            .get("icy-metaint")
            .and_then(|v| v.to_str().ok()?.trim().parse::<usize>().ok())
            .filter(|&metaint| metaint > 0)
            .map(Icy::new);
        Ok(Live {
            response,
            icy,
            on_title: Box::new(on_title),
            content_type,
            _permit: permit,
        })
    }
}

/// A stream being played. Dropping it closes the connection to the station.
pub struct Live {
    response: Answer,
    icy: Option<Icy>,
    on_title: Box<dyn Fn(String) + Send>,
    content_type: String,
    _permit: Permit,
}

impl Live {
    /// The type of the audio, as the station gave it, without parameters.
    pub fn content_type(&self) -> &str {
        &self.content_type
    }

    /// The next audio, without metadata; `None` when the station ends the stream. An error when
    /// the station fails or sends nothing for 15 seconds.
    pub async fn next(&mut self) -> Option<Result<Bytes, String>> {
        loop {
            let chunk = match self.response.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => return None,
                Err(e) => return Some(Err(e)),
            };
            let Some(icy) = &mut self.icy else {
                return Some(Ok(chunk));
            };
            let mut audio = Vec::with_capacity(chunk.len());
            if let Some(title) = icy.push(&chunk, &mut audio) {
                (self.on_title)(title);
            }
            if !audio.is_empty() {
                return Some(Ok(Bytes::from(audio)));
            }
        }
    }
}

/// The answer of a station: HTTP, or Shoutcast v1, which reqwest cannot read.
enum Answer {
    Http(Response),
    Shoutcast(Shoutcast),
}

impl Answer {
    fn headers(&self) -> &HeaderMap {
        match self {
            Self::Http(response) => response.headers(),
            Self::Shoutcast(answer) => &answer.headers,
        }
    }

    /// The next bytes of the body; `None` at its end.
    async fn chunk(&mut self) -> Result<Option<Bytes>, String> {
        match self {
            Self::Http(response) => response.chunk().await.map_err(|e| causes(&e)),
            Self::Shoutcast(answer) => answer.chunk().await,
        }
    }
}

/// One stream open: counted until dropped.
struct Permit(Arc<AtomicUsize>);

impl Permit {
    fn take(open: &Arc<AtomicUsize>, max: usize) -> Option<Self> {
        open.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
            (n < max).then_some(n + 1)
        })
        .ok()?;
        Some(Self(open.clone()))
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A GET of `url` asking for ICY metadata; an error unless it succeeds. A Shoutcast v1 answer,
/// which reqwest refuses, is asked again with [`shoutcast::request`].
async fn request(outbound: &Outbound, url: &Url) -> Result<Answer, Error> {
    let sent = outbound
        .get(url)
        .map_err(Error::Failed)?
        .header("icy-metadata", "1")
        .send()
        .await;
    let response = match sent {
        Ok(response) => response,
        Err(e) if causes(&e).contains(shoutcast::REFUSED) => {
            // After redirects, the URL that answered.
            let url = e.url().unwrap_or(url);
            let answer = shoutcast::request(outbound, url).await;
            return answer.map(Answer::Shoutcast).map_err(Error::Failed);
        }
        Err(e) => return Err(Error::Failed(causes(&e))),
    };
    if !response.status().is_success() {
        return Err(Error::Failed(format!("{url}: {}", response.status())));
    }
    Ok(Answer::Http(response))
}

/// The type of an answer without parameters, in lower case; empty without one.
fn kind(headers: &HeaderMap) -> String {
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
fn audio_type(headers: &HeaderMap) -> Result<String, Error> {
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
async fn read(response: &mut Answer, max: usize) -> Result<String, Error> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(Error::Failed)? {
        body.extend_from_slice(&chunk);
        if body.len() > max {
            return Err(Error::Failed("a playlist too large".to_owned()));
        }
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

/// An error with its causes: reqwest keeps the reason of a refused redirect in a source.
fn causes(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text = format!("{text}: {cause}");
        source = cause.source();
    }
    text
}

#[cfg(test)]
mod tests;

//! The radio stream proxy: every stream goes through the server, so the station never
//! sees the listener, HTTPS pages can play it, and the title on air comes from its ICY metadata.
//! A playlist (PLS, M3U) leads to its first stream; the audio reaches the listener without the
//! metadata. Connections go through the SSRF protection of [`crate::outbound`].

mod icy;
mod playlist;
mod response;
mod shoutcast;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bytes::Bytes;
use melodico_core::metrics::radio::{Decision, End, Relay, Slot, capacity};
use reqwest::Response;
use reqwest::header::HeaderMap;
use response::{audio_type, kind, read, resolve};
use std::time::Instant;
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
        self.open_observed(url, local, max, on_title, &mut Decision::Other)
            .await
    }

    /// Keep the service error for the API and classify the failure at its source.
    pub async fn open_observed(
        &self,
        url: &str,
        local: bool,
        max: usize,
        on_title: impl Fn(String) + Send + 'static,
        outcome: &mut Decision,
    ) -> Result<Live, Error> {
        capacity(max);
        let permit = Permit::take(&self.open, max).ok_or_else(|| {
            *outcome = Decision::Capacity;
            Error::Busy
        })?;
        let url = Url::parse(url.trim()).map_err(|e| {
            *outcome = Decision::InvalidSource;
            Error::Failed(format!("{url}: {e}"))
        })?;
        let outbound = if local { &self.local } else { &self.public };
        let mut response = request(outbound, &url, outcome).await?;
        if playlist::is_playlist(&url, &kind(response.headers())) {
            let text = read(&mut response, playlist::MAX_BYTES, outcome).await?;
            let stream = resolve(&url, &text, outcome)?;
            response = request(outbound, &stream, outcome).await?;
            if playlist::is_playlist(&stream, &kind(response.headers())) {
                // An HLS stream behind a wrapper still gets its own error.
                let text = read(&mut response, playlist::MAX_BYTES, outcome).await?;
                resolve(&stream, &text, outcome)?;
                *outcome = Decision::InvalidSource;
                return Err(Error::Failed("a playlist in a playlist".to_owned()));
            }
        }
        let content_type =
            audio_type(response.headers()).inspect_err(|_| *outcome = Decision::Unsupported)?;
        *outcome = Decision::Ok;
        let icy = response
            .headers()
            .get("icy-metaint")
            .and_then(|v| v.to_str().ok()?.trim().parse::<usize>().ok())
            .filter(|&metaint| metaint > 0)
            .map(Icy::new);
        Ok(Live {
            response,
            relay: None,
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
    relay: Option<Relay>,
    icy: Option<Icy>,
    on_title: Box<dyn Fn(String) + Send>,
    content_type: String,
    _permit: Permit,
}

impl Live {
    /// Attach only to playback bodies. A station probe reads no live audio.
    pub fn observe(&mut self, relay: Relay) {
        self.relay = Some(relay);
    }

    /// The type of the audio, as the station gave it, without parameters.
    pub fn content_type(&self) -> &str {
        &self.content_type
    }

    /// The next audio, without metadata; `None` when the station ends the stream. An error when
    /// the station fails or sends nothing for 15 seconds.
    pub async fn next(&mut self) -> Option<Result<Bytes, String>> {
        loop {
            let started = Instant::now();
            let result = self.response.chunk().await;
            if !matches!(result, Ok(Some(_)))
                && let Some(icy) = self.icy.as_mut()
            {
                icy.finish();
            }
            if let Some(relay) = self.relay.as_mut() {
                let bytes = match &result {
                    Ok(Some(chunk)) => chunk.len(),
                    _ => 0,
                };
                relay.read(started.elapsed(), bytes);
                match &result {
                    Ok(Some(_)) => {}
                    Ok(None) => relay.finish(End::Eof),
                    Err(error) if error.timeout => relay.finish(End::Idle),
                    Err(_) => relay.finish(End::Error),
                }
            }
            let chunk = match result {
                Ok(Some(chunk)) => chunk,
                Ok(None) => return None,
                Err(e) => return Some(Err(e.message)),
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

struct ReadError {
    message: String,
    timeout: bool,
}

impl ReadError {
    fn decision(&self) -> Decision {
        if self.timeout {
            Decision::Timeout
        } else {
            Decision::Network
        }
    }
}

impl Answer {
    fn headers(&self) -> &HeaderMap {
        match self {
            Self::Http(response) => response.headers(),
            Self::Shoutcast(answer) => &answer.headers,
        }
    }

    /// The next bytes of the body; `None` at its end.
    async fn chunk(&mut self) -> Result<Option<Bytes>, ReadError> {
        match self {
            Self::Http(response) => response.chunk().await.map_err(|e| ReadError {
                timeout: e.is_timeout(),
                message: causes(&e),
            }),
            Self::Shoutcast(answer) => answer.chunk().await,
        }
    }
}

/// One stream open: counted until dropped.
struct Permit {
    open: Arc<AtomicUsize>,
    _slot: Slot,
}

impl Permit {
    fn take(open: &Arc<AtomicUsize>, max: usize) -> Option<Self> {
        open.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
            (n < max).then_some(n + 1)
        })
        .ok()?;
        Some(Self {
            open: open.clone(),
            _slot: Slot::acquired(),
        })
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.open.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A GET of `url` asking for ICY metadata; an error unless it succeeds. A Shoutcast v1 answer,
/// which reqwest refuses, is asked again with [`shoutcast::request`].
async fn request(outbound: &Outbound, url: &Url, outcome: &mut Decision) -> Result<Answer, Error> {
    let sent = outbound
        .get(url)
        .inspect_err(|_| *outcome = Decision::Denied)
        .map_err(Error::Failed)?
        .header("icy-metadata", "1")
        .send()
        .await;
    let response = match sent {
        Ok(response) => response,
        Err(e) if causes(&e).contains(shoutcast::REFUSED) => {
            // After redirects, the URL that answered.
            let url = e.url().unwrap_or(url);
            let answer = shoutcast::request(outbound, url, outcome).await;
            melodico_core::metrics::radio::shoutcast_fallback(answer.is_ok());
            return answer.map(Answer::Shoutcast).map_err(Error::Failed);
        }
        Err(e) => {
            *outcome = if e.is_timeout() {
                Decision::Timeout
            } else if e.is_redirect() {
                Decision::Denied
            } else {
                Decision::Network
            };
            return Err(Error::Failed(causes(&e)));
        }
    };
    if !response.status().is_success() {
        *outcome = Decision::Network;
        return Err(Error::Failed(format!("{url}: {}", response.status())));
    }
    Ok(Answer::Http(response))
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

//! Exact lookup by the local file's tags. No account, upload or background search.
use std::time::Duration;

use reqwest::{StatusCode, header::RETRY_AFTER};
use serde::Deserialize;
use tokio::{sync::Mutex, time::Instant};
use url::Url;

const ENDPOINT: &str = "https://lrclib.net/api/get";
const MAX_BYTES: usize = 1024 * 1024;
const INTERVAL: Duration = Duration::from_secs(1);

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub instrumental: bool,
    pub synced_lyrics: Option<String>,
    pub plain_lyrics: Option<String>,
}

#[derive(Debug)]
pub struct Unavailable;

/// One per server. No redirects (the query contains library data), no errors carrying the URL.
pub struct Lrclib {
    endpoint: Url,
    http: reqwest::Client,
    next: Mutex<Instant>,
}

impl Lrclib {
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::at(Url::parse(ENDPOINT).expect("static endpoint"))
    }

    /// The test harness points this at its private HTTP server.
    pub fn at(endpoint: Url) -> Result<Self, reqwest::Error> {
        crate::install_crypto_provider();
        let http = reqwest::Client::builder()
            .user_agent(concat!(
                "melodico/",
                env!("CARGO_PKG_VERSION"),
                " (https://melodico.app)"
            ))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()?;
        Ok(Self {
            endpoint,
            http,
            next: Mutex::new(Instant::now()),
        })
    }

    /// Only a definite 404 can become a cached miss. Hold the lock through the response
    /// so that a Retry-After also applies to every queued request.
    pub async fn lookup(
        &self,
        artist: &str,
        title: &str,
        album: Option<&str>,
        seconds: i64,
    ) -> Result<Option<Record>, Unavailable> {
        let mut url = self.endpoint.clone();
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("track_name", title)
                .append_pair("artist_name", artist);
            if let Some(album) = album {
                query.append_pair("album_name", album);
            }
            if (1..=3600).contains(&seconds) {
                query.append_pair("duration", &seconds.to_string());
            }
        }
        let mut next = self.next.lock().await;
        if *next > Instant::now() + INTERVAL {
            return Err(Unavailable);
        }
        tokio::time::sleep_until(*next).await;
        *next = Instant::now() + INTERVAL;
        let mut response = self.http.get(url).send().await.map_err(|_| Unavailable)?;
        match response.status() {
            StatusCode::NOT_FOUND => return Ok(None),
            StatusCode::TOO_MANY_REQUESTS => {
                let seconds = response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(60);
                *next = Instant::now() + Duration::from_secs(u64::from(seconds) + 1);
                return Err(Unavailable);
            }
            StatusCode::OK => (),
            _ => return Err(Unavailable),
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| Unavailable)? {
            if chunk.len() > MAX_BYTES - bytes.len() {
                return Err(Unavailable);
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| Unavailable)
    }
}

#[cfg(test)]
mod tests;

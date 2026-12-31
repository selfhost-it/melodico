//! Exact lookup by the local file's tags. Requests share one server-wide rate limit.
use std::time::{Duration, SystemTime};

use melodico_core::metrics::providers::{Call, Operation, Outcome};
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
pub enum Unavailable {
    Temporary,
    Retry(Instant),
}

fn retry_after(value: &str) -> Option<Duration> {
    if let Ok(seconds) = value.parse::<u32>() {
        return Some(Duration::from_secs(u64::from(seconds)));
    }
    let deadline = httpdate::parse_http_date(value).ok()?;
    Some(
        deadline
            .duration_since(SystemTime::now())
            .unwrap_or_default(),
    )
}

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

    /// Restore the batch's persisted Retry-After before serving any lookups.
    pub async fn restore_delay(&self, delay: Duration) {
        let mut next = self.next.lock().await;
        *next = (*next).max(Instant::now() + delay);
    }

    /// Batch workers wait outside the interactive lookup lock, then recheck
    /// the setting and the local recording before calling lookup.
    pub async fn ready_at(&self) -> Instant {
        *self.next.lock().await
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
        let mut call = Call::new(Operation::Lyrics);
        self.lookup_attempt(artist, title, album, seconds, &mut call)
            .await
    }

    /// A batch reuses one observation across automatic retries of one item.
    pub async fn lookup_attempt(
        &self,
        artist: &str,
        title: &str,
        album: Option<&str>,
        seconds: i64,
        call: &mut Call,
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
        let wait = Operation::Lyrics.throttle();
        let mut next = self.next.lock().await;
        if *next > Instant::now() + INTERVAL {
            return Err(Unavailable::Retry(*next));
        }
        tokio::time::sleep_until(*next).await;
        *next = Instant::now() + INTERVAL;
        drop(wait);
        call.start();
        let mut response = self
            .http
            .get(url)
            .send()
            .await
            .inspect_err(|e| crate::network(call, e))
            .map_err(|_| Unavailable::Temporary)?;
        let status = response.status();
        if status != StatusCode::OK {
            call.end(match status {
                StatusCode::NOT_FOUND => Outcome::Empty,
                code if code.is_success() => Outcome::Invalid,
                code => Outcome::http(code.as_u16()),
            });
        }
        match status {
            StatusCode::NOT_FOUND => return Ok(None),
            status
                if status == StatusCode::TOO_MANY_REQUESTS
                    || (status == StatusCode::SERVICE_UNAVAILABLE
                        && response.headers().contains_key(RETRY_AFTER)) =>
            {
                let wait = response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(retry_after)
                    .unwrap_or(Duration::from_secs(60));
                *next = Instant::now() + wait.max(INTERVAL);
                return Err(Unavailable::Retry(*next));
            }
            StatusCode::OK => (),
            _ => return Err(Unavailable::Temporary),
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .inspect_err(|e| crate::network(call, e))
            .map_err(|_| Unavailable::Temporary)?
        {
            if chunk.len() > MAX_BYTES - bytes.len() {
                call.end(Outcome::Invalid);
                return Err(Unavailable::Temporary);
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes)
            .inspect(|_| call.end(Outcome::Ok))
            .inspect_err(|_| call.end(Outcome::Invalid))
            .map(Some)
            .map_err(|_| Unavailable::Temporary)
    }
}

#[cfg(test)]
mod tests;

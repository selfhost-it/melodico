//! On-demand access to the Open Library catalog and Covers API.

mod api;
mod archive;
pub use archive::{Archive, Fetch};
mod normalize;
pub mod query;
mod raw;
pub use api::WorkSearch;
mod cache;
mod error;
mod settings;

use std::sync::Arc;
use std::time::Duration;

use melodico_core::{config, db::Db};
use reqwest::{Response, header::RETRY_AFTER};
use serde_json::Value;
use tokio::sync::Mutex;
use url::Url;

use crate::limit::Limiter;
use cache::Cache;
pub use error::Error;
pub use settings::{ENABLED_KEY, enabled};

pub const API_URL: &str = "https://openlibrary.org/";
pub const COVERS_URL: &str = "https://covers.openlibrary.org/";
pub const PROJECT_URL: &str = "https://github.com/selfhost-it/melodico";
const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const BACKOFF: Duration = Duration::from_secs(1);

pub fn user_agent(contact: Option<&str>) -> String {
    let contact = contact.map_or_else(|| format!("+{PROJECT_URL}"), str::to_owned);
    format!("melodico/{} ({contact})", env!("CARGO_PKG_VERSION"))
}

#[derive(Clone)]
pub struct OpenLibrary {
    db: Db,
    http: reqwest::Client,
    api: Url,
    covers: Url,
    limiter: Arc<Limiter>,
    searches: Arc<Mutex<Cache>>,
}

#[derive(Debug, Clone)]
pub(crate) struct Answer {
    pub body: Value,
    pub path: String,
}

impl OpenLibrary {
    pub fn new(db: Db, config: &config::OpenLibrary) -> Result<Self, Error> {
        crate::install_crypto_provider();
        let http = reqwest::Client::builder()
            .user_agent(user_agent(config.contact.as_deref()))
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| Error::Client(e.to_string()))?;
        let limit = if config.contact.is_some() { 3 } else { 1 };
        Ok(Self {
            db,
            http,
            api: config
                .api_url
                .clone()
                .unwrap_or_else(|| Url::parse(API_URL).unwrap()),
            covers: config
                .covers_url
                .clone()
                .unwrap_or_else(|| Url::parse(COVERS_URL).unwrap()),
            limiter: Arc::new(Limiter::new(limit, Duration::from_secs(1))),
            searches: Arc::default(),
        })
    }

    pub async fn check_enabled(&self) -> Result<(), Error> {
        if enabled(&self.db).await {
            Ok(())
        } else {
            Err(Error::Disabled)
        }
    }

    pub(crate) async fn get_json(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Answer, Error> {
        self.check_enabled().await?;
        let mut url = self
            .api
            .join(path)
            .map_err(|e| Error::Client(e.to_string()))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        if !matches!(path, "search.json" | "search/authors.json") {
            return self.fetch_json(&url).await;
        }
        let lock = self.searches.lock().await.request_lock(&url);
        let _request = lock.lock().await;
        if let Some(answer) = self.searches.lock().await.get(&url) {
            return Ok(answer);
        }
        let answer = self.fetch_json(&url).await?;
        self.searches.lock().await.insert(url, answer.clone());
        Ok(answer)
    }

    async fn fetch_json(&self, url: &Url) -> Result<Answer, Error> {
        let response = self.request(url).await?;
        let path = response.url().path().to_owned();
        let bytes = response.bytes().await.map_err(Error::network)?;
        let body = serde_json::from_slice(&bytes).map_err(|e| Error::Invalid(e.to_string()))?;
        Ok(Answer { body, path })
    }

    pub(crate) async fn get_image(&self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        let mut url = self
            .covers
            .join(path)
            .map_err(|e| Error::Client(e.to_string()))?;
        url.set_query(Some("default=false"));
        let mut response = match self.request(&url).await {
            Err(Error::NotFound) => return Ok(None),
            result => result?,
        };
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(Error::network)? {
            if bytes.len() + chunk.len() > MAX_IMAGE_BYTES {
                return Err(Error::Invalid("image exceeds 10 MiB".into()));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(Some(bytes))
    }

    async fn request(&self, url: &Url) -> Result<Response, Error> {
        let mut wait = BACKOFF;
        for attempt in 1..=3 {
            self.limiter.acquire().await;
            self.check_enabled().await?;
            match self.http.get(url.clone()).send().await {
                Err(e) if attempt < 3 && e.is_connect() && !e.is_timeout() => {}
                Err(e) => return Err(Error::network(e)),
                Ok(response) => match response.status().as_u16() {
                    200..=299 => return Ok(response),
                    404 => return Err(Error::NotFound),
                    429 => {
                        let after = response
                            .headers()
                            .get(RETRY_AFTER)
                            .and_then(|v| v.to_str().ok()?.parse().ok())
                            .unwrap_or(0);
                        if attempt == 3 || after > 10 {
                            return Err(Error::Busy);
                        }
                        wait = wait.max(Duration::from_secs(after));
                    }
                    502..=504 if attempt < 3 => {}
                    status @ 500..=599 => return Err(Error::Unreachable(format!("HTTP {status}"))),
                    status => return Err(Error::Status(status)),
                },
            }
            tracing::warn!(
                path = url.path(),
                attempt,
                ?wait,
                "retrying Open Library request"
            );
            tokio::time::sleep(wait).await;
            wait = BACKOFF * 2;
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests;

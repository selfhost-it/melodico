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

use melodico_core::metrics::providers::{Call, Operation, Outcome};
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
    outcome: Outcome,
}

fn usable(body: &Value, kind: char) -> bool {
    let field = if kind == 'A' { "name" } else { "title" };
    raw::key(body).and_then(|k| raw::id(k, kind)).is_some() && raw::text(&body[field]).is_some()
}

fn page_outcome(body: &Value, count: &str, items: &str, kind: char) -> Outcome {
    match (body[count].as_u64(), body[items].as_array()) {
        (None, _) => Outcome::Invalid,
        (_, Some(items)) if items.iter().any(|entry| usable(entry, kind)) => Outcome::Ok,
        (Some(0), _) | (_, Some(_)) => Outcome::Empty,
        _ => Outcome::Invalid,
    }
}

// Inspect the same fields as the consumer without normalizing or copying the whole record.
// Use the original relative path so that a mirror prefix or an HTTP redirect cannot change its kind.
fn json_outcome(resource: &str, body: &Value) -> Outcome {
    let kind = match resource {
        "search.json" => return page_outcome(body, "numFound", "docs", 'W'),
        "search/authors.json" => return page_outcome(body, "numFound", "docs", 'A'),
        path if path.starts_with("subjects/") => {
            return page_outcome(body, "work_count", "works", 'W');
        }
        path if path.ends_with("/editions.json") || path.ends_with("/works.json") => {
            let kind = if path.ends_with("/editions.json") {
                'M'
            } else {
                'W'
            };
            return page_outcome(body, "size", "entries", kind);
        }
        path if path.ends_with("/ratings.json") => {
            return match normalize::rating(body) {
                Ok(Some(_)) => Outcome::Ok,
                Ok(None) => Outcome::Empty,
                Err(_) => Outcome::Invalid,
            };
        }
        path if path.starts_with("authors/") => 'A',
        path if path.starts_with("works/") => 'W',
        _ => 'M',
    };
    match raw::redirect(body, kind) {
        Err(Error::NotFound) => Outcome::Empty,
        Ok(Some(_)) => Outcome::Ok,
        Ok(None) if usable(body, kind) => Outcome::Ok,
        Err(_) | Ok(None) => Outcome::Invalid,
    }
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
            return self.fetch_json(&url, path, Operation::BookImport).await;
        }
        let lock = self.searches.lock().await.request_lock(&url);
        let _request = lock.lock().await;
        if let Some(answer) = self.searches.lock().await.get(&url) {
            return Ok(answer);
        }
        let answer = self.fetch_json(&url, path, Operation::BookSearch).await?;
        self.searches.lock().await.insert(url, answer.clone());
        Ok(answer)
    }

    async fn fetch_json(
        &self,
        url: &Url,
        resource: &str,
        operation: Operation,
    ) -> Result<Answer, Error> {
        let mut call = Call::new(operation);
        let response = self.request(url, &mut call).await?;
        let path = response.url().path().to_owned();
        let bytes = response
            .bytes()
            .await
            .inspect_err(|e| crate::network(&mut call, e))
            .map_err(Error::network)?;
        let body: Value = serde_json::from_slice(&bytes).map_err(|e| {
            call.end(Outcome::Invalid);
            Error::Invalid(e.to_string())
        })?;
        let outcome = json_outcome(resource, &body);
        call.end(outcome);
        Ok(Answer {
            body,
            path,
            outcome,
        })
    }

    pub(crate) async fn get_image(&self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        let mut url = self
            .covers
            .join(path)
            .map_err(|e| Error::Client(e.to_string()))?;
        url.set_query(Some("default=false"));
        let mut call = Call::new(Operation::BookImport);
        let mut response = match self.request(&url, &mut call).await {
            Err(Error::NotFound) => return Ok(None),
            result => result?,
        };
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .inspect_err(|e| crate::network(&mut call, e))
            .map_err(Error::network)?
        {
            if bytes.len() + chunk.len() > MAX_IMAGE_BYTES {
                call.end(Outcome::Invalid);
                return Err(Error::Invalid("image exceeds 10 MiB".into()));
            }
            bytes.extend_from_slice(&chunk);
        }
        call.end(if crate::files::is_jpeg(&bytes) {
            Outcome::Ok
        } else {
            Outcome::Invalid
        });
        Ok(Some(bytes))
    }

    async fn request(&self, url: &Url, call: &mut Call) -> Result<Response, Error> {
        let mut wait = BACKOFF;
        for attempt in 1..=3 {
            {
                let _wait = call.operation().throttle();
                self.limiter.acquire().await;
            }
            self.check_enabled().await?;
            call.start();
            let result = self.http.get(url.clone()).send().await;
            match &result {
                Err(e) => crate::network(call, e),
                Ok(response) if !response.status().is_success() => {
                    let status = response.status().as_u16();
                    call.end(if status == 404 {
                        Outcome::Empty
                    } else {
                        Outcome::http(status)
                    });
                }
                Ok(_) => {}
            }
            match result {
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
            call.backoff();
            tracing::warn!(
                path = url.path(),
                attempt,
                ?wait,
                "retrying Open Library request"
            );
            {
                let _wait = call.operation().throttle();
                tokio::time::sleep(wait).await;
            }
            wait = BACKOFF * 2;
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests;

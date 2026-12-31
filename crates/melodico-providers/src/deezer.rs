//! Client of the public Deezer API (no key). It sends at most 40 requests in any 5 seconds, tries
//! again after the quota error, and sends nothing while the setting "Deezer on" is off. See
//! docs/deezer.md.

mod api;
mod archive;
mod error;
pub mod matching;
pub mod models;
mod search;
mod settings;

use std::sync::Arc;
use std::time::Duration;

use melodico_core::db::Db;
use melodico_core::metrics::providers::{Call, Operation, Outcome};
use reqwest::StatusCode;
use serde::de::DeserializeOwned;
use url::Url;

use crate::limit::Limiter;
pub use archive::Archive;
pub use error::Error;
pub use search::{Found, Local, MAX_RESULTS, album_id};
pub use settings::{ENABLED_KEY, enabled};

/// The public API.
pub const BASE_URL: &str = "https://api.deezer.com/";
/// Attempts of a request that meets the quota error, the first included.
const ATTEMPTS: u32 = 3;
/// The wait before the second attempt; it doubles before each next one.
const BACKOFF: Duration = Duration::from_secs(2);

/// The Deezer client. Clones share the connections and the rate limit.
#[derive(Clone, Debug)]
pub struct Deezer {
    http: reqwest::Client,
    base: Url,
    db: Db,
    limiter: Arc<Limiter>,
}

impl Deezer {
    /// A client of the API at `base` ([`BASE_URL`], or a fake server in tests). It reads the
    /// setting "Deezer on" from `db` before every request.
    pub fn new(db: Db, base: Url) -> Result<Self, Error> {
        crate::install_crypto_provider();
        let http = reqwest::Client::builder()
            .user_agent(concat!("melodico/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| Error::Client(e.to_string()))?;
        Ok(Self {
            http,
            base,
            db,
            limiter: Arc::new(Limiter::new(40, Duration::from_secs(5))),
        })
    }

    /// `GET {base}{path}?{query}`, its JSON body read as `T`.
    pub async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, Error> {
        self.get_with(path, query, |_| false).await
    }

    async fn get_with<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
        empty: impl Fn(&T) -> bool,
    ) -> Result<T, Error> {
        if !enabled(&self.db).await {
            return Err(Error::Disabled);
        }
        let mut url = self
            .base
            .join(path)
            .map_err(|e| Error::Client(e.to_string()))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let mut call = Call::new(if path.starts_with("search/") {
            Operation::DeezerSearch
        } else {
            Operation::DeezerImport
        });
        let mut attempt = 1;
        loop {
            {
                let _wait = call.operation().throttle();
                self.limiter.acquire().await;
            }
            call.start();
            let result = self.once(&url, &mut call).await;
            call.end(match &result {
                Ok(data) if empty(data) => Outcome::Empty,
                Ok(_) => Outcome::Ok,
                Err(Error::Quota) => Outcome::RateLimit,
                Err(Error::NotFound) => Outcome::Empty,
                Err(Error::Invalid(_)) => Outcome::Invalid,
                Err(_) => Outcome::Other,
            });
            if !matches!(result, Err(Error::Quota)) || attempt == ATTEMPTS {
                return result;
            }
            call.backoff();
            let wait = BACKOFF * 2u32.pow(attempt - 1);
            tracing::warn!(path, attempt, ?wait, "Deezer quota exceeded: trying again");
            {
                let _wait = call.operation().throttle();
                tokio::time::sleep(wait).await;
            }
            attempt += 1;
        }
    }

    /// One attempt of `get`.
    async fn once<T: DeserializeOwned>(&self, url: &Url, call: &mut Call) -> Result<T, Error> {
        let response = self
            .http
            .get(url.clone())
            .send()
            .await
            .inspect_err(|e| crate::network(call, e))
            .map_err(Error::network)?;
        check_status(response.status(), call)?;
        let body = response
            .bytes()
            .await
            .inspect_err(|e| crate::network(call, e))
            .map_err(Error::network)?;
        error::check(&body)?;
        serde_json::from_slice(&body).map_err(|e| Error::Invalid(e.to_string()))
    }
}

/// The error of an HTTP status that is not a success.
fn check_status(status: StatusCode, call: &mut Call) -> Result<(), Error> {
    if !status.is_success() {
        call.end(if status == StatusCode::NOT_FOUND {
            Outcome::Empty
        } else {
            Outcome::http(status.as_u16())
        });
    }
    if status == StatusCode::NOT_FOUND {
        return Err(Error::NotFound);
    }
    if status.is_server_error() {
        return Err(Error::Unreachable(format!("HTTP {status}")));
    }
    if !status.is_success() {
        return Err(Error::Status(status.as_u16()));
    }
    Ok(())
}

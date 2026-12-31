//! The radio-browser client (<https://api.radio-browser.info>): the servers of its DNS in random
//! order; a server that does not answer passes the request to the next.

pub mod catalog;
mod clicks;
mod discovery;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use melodico_core::metrics::providers::{Call, Operation, Outcome};
use url::Url;

pub use clicks::Clicks;
pub use discovery::{Dns, FALLBACK, HOST, SystemDns, discover};

/// The User-Agent of every request: radio-browser asks for one that names the app.
pub const USER_AGENT: &str = concat!("melodico/", env!("CARGO_PKG_VERSION"));
/// Longest wait for a connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest wait for the next bytes of an answer: a server that stops sending passes the request
/// to the next.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest request: a page of 1,000 stations is about 1.2 MB, also from a slow server.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);
/// The largest answer read, in bytes: a page of 1,000 stations takes about 1.2 MB.
const MAX_ANSWER: usize = 8 << 20;

/// A client of radio-browser.
pub struct RadioBrowser {
    http: reqwest::Client,
    servers: Vec<Url>,
    /// The server asked first: the last one that answered.
    current: AtomicUsize,
}

/// Why a server gave no answer.
enum Failure {
    /// The server failed: the next one may answer.
    Next(String),
    /// The request is wrong (4xx): every server would refuse it.
    Final(String),
}

impl RadioBrowser {
    /// A client of the servers that the DNS gives, in random order.
    pub async fn discover() -> Result<Self, String> {
        let servers = discover(&SystemDns)
            .await
            .into_iter()
            .filter_map(|name| Url::parse(&format!("https://{name}/")).ok())
            .collect();
        Self::new(servers)
    }

    /// A client of `servers`, asked in this order.
    pub fn new(servers: Vec<Url>) -> Result<Self, String> {
        Self::build(servers, READ_TIMEOUT)
    }

    fn build(servers: Vec<Url>, read_timeout: Duration) -> Result<Self, String> {
        if servers.is_empty() {
            return Err("radio-browser: no server".to_owned());
        }
        crate::install_crypto_provider();
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(read_timeout)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|e| format!("radio-browser: {e}"))?;
        Ok(Self {
            http,
            servers,
            current: AtomicUsize::new(0),
        })
    }

    /// The body of `GET <server>/<path>?<query>` from the first server that answers, starting
    /// from the last one that did. A server that cannot be reached, times out or answers with a
    /// server error passes the request to the next; a client error (4xx) ends it.
    pub async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Vec<u8>, String> {
        self.get_with(path, query, |body| {
            // A rejected click must not trigger another dispatch.
            let outcome = if path.starts_with("json/url/") {
                match serde_json::from_slice::<serde_json::Value>(body)
                    .ok()
                    .and_then(|reply| {
                        let ok = &reply["ok"];
                        ok.as_bool().or_else(|| ok.as_str()?.parse::<bool>().ok())
                    }) {
                    Some(true) => Outcome::Ok,
                    Some(false) => Outcome::Other,
                    None => Outcome::Invalid,
                }
            } else {
                Outcome::Ok
            };
            Ok(((), outcome))
        })
        .await
        .map(|(body, ())| body)
    }

    async fn get_with<T>(
        &self,
        path: &str,
        query: &[(&str, &str)],
        parse: impl FnOnce(&[u8]) -> Result<(T, Outcome), String>,
    ) -> Result<(Vec<u8>, T), String> {
        let operation = if path.starts_with("json/url/") {
            Operation::Click
        } else {
            Operation::Catalog
        };
        let mut call = Call::new(operation);
        let first = self.current.load(Ordering::Relaxed);
        let mut error = String::new();
        for i in 0..self.servers.len() {
            let index = (first + i) % self.servers.len();
            let server = &self.servers[index];
            let mut url = server
                .join(path)
                .map_err(|e| format!("radio-browser: {path}: {e}"))?;
            url.query_pairs_mut().extend_pairs(query);
            if let Some(previous) = call.start()
                && path == "json/stations"
            {
                let reason = match previous {
                    Outcome::Timeout => "timeout",
                    Outcome::Network => "network",
                    Outcome::Invalid => "invalid",
                    _ => "other",
                };
                melodico_core::metrics::metrics().catalog_failover(reason);
            }
            match self.fetch(url, &mut call).await {
                Ok(body) => {
                    self.current.store(index, Ordering::Relaxed);
                    let (data, result) =
                        parse(&body).inspect_err(|_| call.end(Outcome::Invalid))?;
                    call.end(result);
                    return Ok((body, data));
                }
                Err(Failure::Final(e)) => return Err(e),
                Err(Failure::Next(e)) => {
                    tracing::warn!(%server, error = %e, "radio-browser server failed: trying the next");
                    error = e;
                }
            }
        }
        Err(format!("radio-browser: no server answered: {error}"))
    }

    async fn fetch(&self, url: Url, call: &mut Call) -> Result<Vec<u8>, Failure> {
        let next = |e: reqwest::Error| Failure::Next(e.without_url().to_string());
        let response = self
            .http
            .get(url)
            .send()
            .await
            .inspect_err(|e| crate::network(call, e))
            .map_err(next)?;
        let status = response.status();
        if !status.is_success() {
            call.end(Outcome::http(status.as_u16()));
        }
        if status.is_client_error() {
            return Err(Failure::Final(format!("radio-browser: {status}")));
        }
        if !status.is_success() {
            return Err(Failure::Next(status.to_string()));
        }
        // The servers are run by volunteers: an answer is read up to a bound, not whole.
        let mut response = response;
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .inspect_err(|e| crate::network(call, e))
            .map_err(next)?
        {
            if body.len() + chunk.len() > MAX_ANSWER {
                call.end(Outcome::Invalid);
                return Err(Failure::Next(format!("an answer over {MAX_ANSWER} bytes")));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests;

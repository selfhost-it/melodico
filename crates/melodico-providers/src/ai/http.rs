//! The HTTP client of the AI providers and what they share: authentication, errors, JSON answers.

use std::fmt;
use std::sync::LazyLock;
use std::time::Duration;

use reqwest::header::{HeaderValue, RETRY_AFTER};
use reqwest::{Client, RequestBuilder};
use serde_json::Value;

use super::AiError;
use super::error::from_status;

/// How long a call may take when the request gives no timeout (model lists).
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// One client for every provider, so connections are reused.
static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    crate::install_crypto_provider();
    Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(DEFAULT_TIMEOUT)
        .build()
        .expect("an HTTP client with the default TLS settings")
});

pub(crate) fn client() -> Client {
    CLIENT.clone()
}

/// How melodico authenticates to a provider. `Debug` never shows the secret.
#[derive(Clone)]
pub enum Auth {
    /// No authentication: an Ollama server open to melodico.
    None,
    /// `Authorization: Bearer <key>`: the API key of OpenAI-compatible providers, or the token of
    /// an Ollama server behind a proxy.
    Bearer(String),
    /// HTTP basic authentication: the credentials of an Ollama server behind a proxy.
    Basic { user: String, password: String },
}

impl fmt::Debug for Auth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::None => "Auth::None",
            Self::Bearer(_) => "Auth::Bearer(…)",
            Self::Basic { .. } => "Auth::Basic(…)",
        })
    }
}

impl Auth {
    /// `request` with these credentials; reqwest marks the header sensitive.
    pub(crate) fn apply(&self, request: RequestBuilder) -> RequestBuilder {
        match self {
            Self::None => request,
            Self::Bearer(key) => request.bearer_auth(key),
            Self::Basic { user, password } => request.basic_auth(user, Some(password)),
        }
    }
}

/// A header value for a key sent in a header of its own (`x-api-key`, `x-goog-api-key`), marked
/// sensitive so it never appears in debug output.
pub(crate) fn key_header(key: &str) -> Result<HeaderValue, AiError> {
    let mut value = HeaderValue::from_str(key).map_err(|_| AiError::InvalidKey)?;
    value.set_sensitive(true);
    Ok(value)
}

/// The JSON answer of `request`, or the error the provider reported.
pub(crate) async fn send(request: RequestBuilder) -> Result<Value, AiError> {
    let response = request.send().await.map_err(|e| network_error(&e))?;
    let status = response.status();
    let retry_after = response
        .headers()
        .get(RETRY_AFTER)
        .and_then(|v| v.to_str().ok()?.trim().parse().ok())
        .map(Duration::from_secs);
    let body = response.text().await.map_err(|e| network_error(&e))?;
    if !status.is_success() {
        return Err(from_status(status.as_u16(), retry_after, &body));
    }
    serde_json::from_str(&body).map_err(|_| AiError::Provider {
        status: status.as_u16(),
        message: "the answer is not JSON".to_owned(),
    })
}

fn network_error(error: &reqwest::Error) -> AiError {
    if error.is_timeout() {
        AiError::Timeout
    } else {
        AiError::Unavailable
    }
}

/// `base` without the slashes at its end, so paths can be appended.
pub(crate) fn trim_url(base: &str) -> String {
    base.trim_end_matches('/').to_owned()
}

/// An answer that lacks what the provider documents.
pub(crate) fn unexpected(what: &str) -> AiError {
    AiError::Provider {
        status: 200,
        message: format!("the answer has no {what}"),
    }
}

//! The errors of the Deezer client, and the errors that Deezer reports in a JSON body.

use std::fmt;

use serde::Deserialize;

/// Why a Deezer request failed.
#[derive(Debug)]
pub enum Error {
    /// The setting "Deezer on" is off: nothing was sent.
    Disabled,
    /// Deezer cannot be reached: no connection, a timeout or a server error. The UI shows
    /// "Deezer unreachable".
    Unreachable(String),
    /// The quota error (`code 4`) came back at every attempt.
    Quota,
    /// No such item: HTTP 404, or `code 800` in the body.
    NotFound,
    /// Another error that Deezer reports in the body.
    Api { code: i64, message: String },
    /// Another HTTP status that is not a success.
    Status(u16),
    /// A body that is not the JSON expected.
    Invalid(String),
    /// The HTTP client cannot be built, or the URL is not valid.
    Client(String),
    /// A file of the local archive cannot be written.
    Storage(String),
}

impl Error {
    pub(super) fn network(e: reqwest::Error) -> Self {
        Self::Unreachable(e.without_url().to_string())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disabled => write!(f, "Deezer is off in the settings"),
            Self::Unreachable(why) => write!(f, "Deezer is unreachable: {why}"),
            Self::Quota => write!(f, "Deezer quota exceeded"),
            Self::NotFound => write!(f, "not found on Deezer"),
            Self::Api { code, message } => write!(f, "Deezer error {code}: {message}"),
            Self::Status(status) => write!(f, "Deezer answered HTTP {status}"),
            Self::Invalid(why) => write!(f, "unexpected answer from Deezer: {why}"),
            Self::Client(why) => write!(f, "Deezer client: {why}"),
            Self::Storage(why) => write!(f, "Deezer archive: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// A body of Deezer: an error, if it is one.
#[derive(Deserialize)]
struct Envelope {
    error: Option<ApiError>,
}

/// `{"error": {"type": "Exception", "message": "Quota limit exceeded", "code": 4}}`
#[derive(Deserialize)]
struct ApiError {
    code: i64,
    #[serde(default)]
    message: String,
}

/// The error in `body`: Deezer reports errors with HTTP 200 and a JSON body.
pub(super) fn check(body: &[u8]) -> Result<(), Error> {
    let Ok(Envelope { error: Some(e) }) = serde_json::from_slice(body) else {
        return Ok(());
    };
    Err(match e.code {
        4 => Error::Quota,
        800 => Error::NotFound,
        code => Error::Api {
            code,
            message: e.message,
        },
    })
}

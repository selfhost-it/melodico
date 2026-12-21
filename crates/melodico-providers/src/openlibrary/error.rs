//! Open Library client and archive errors.

use std::fmt;

/// Why an Open Library request failed.
#[derive(Debug)]
pub enum Error {
    Disabled,
    Unreachable(String),
    Busy,
    NotFound,
    Status(u16),
    Invalid(String),
    Client(String),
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
            Self::Disabled => write!(f, "Open Library is off in the settings"),
            Self::Unreachable(why) => write!(f, "Open Library is unreachable: {why}"),
            Self::Busy => write!(f, "Open Library quota exceeded"),
            Self::NotFound => write!(f, "not found on Open Library"),
            Self::Status(status) => write!(f, "Open Library answered HTTP {status}"),
            Self::Invalid(why) => write!(f, "unexpected answer from Open Library: {why}"),
            Self::Client(why) => write!(f, "Open Library client: {why}"),
            Self::Storage(why) => write!(f, "Open Library archive: {why}"),
        }
    }
}

impl std::error::Error for Error {}

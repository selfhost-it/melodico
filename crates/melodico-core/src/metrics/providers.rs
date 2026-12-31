//! One logical call can include several attempts but has a single outcome.
//! Only provider names and operations known here may reach the registry.
mod ai;
mod workload;
pub use ai::Rejection;
pub use workload::{CoverChoice, Throttle, lyrics_checkpoint, metadata_import};

use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{counter::Counter, family::Family, histogram::Histogram};
use prometheus_client::registry::Unit;

use super::{Domain, metrics};
use crate::ai::Provider;

const BOUNDS: [f64; 15] = [
    0.025, 0.05, 0.1, 0.2, 0.4, 0.75, 1., 1.5, 2., 3., 5., 8., 15., 30., 60.,
];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, EncodeLabelSet)]
struct Request {
    service: &'static str,
    operation: &'static str,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, EncodeLabelSet)]
struct Attempt {
    service: &'static str,
    result: &'static str,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, EncodeLabelSet)]
struct Final {
    service: &'static str,
    operation: &'static str,
    result: &'static str,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, EncodeLabelSet)]
struct Retry {
    service: &'static str,
    reason: &'static str,
}

pub(super) struct Providers {
    ai: ai::Ai,
    workload: workload::Workload,
    attempts: Family<Attempt, Counter>,
    operations: Family<Final, Counter>,
    duration: Family<Request, Histogram>,
    retries: Family<Retry, Counter>,
}

impl Providers {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let attempts = Family::default();
        registry.register(
            "provider_attempts",
            "Outbound attempts by result",
            attempts.clone(),
        );
        let operations = Family::default();
        registry.register(
            "provider_operations",
            "Logical provider calls after retries",
            operations.clone(),
        );
        let duration =
            Family::<Request, Histogram>::new_with_constructor(|| Histogram::new(BOUNDS));
        registry.register_with_unit(
            "provider_request",
            "Provider attempt including response body",
            Unit::Seconds,
            duration.clone(),
        );
        let retries = Family::default();
        registry.register(
            "provider_retries",
            "Repeat attempts dispatched",
            retries.clone(),
        );
        Self {
            ai: ai::Ai::register(registry),
            workload: workload::Workload::register(registry),
            attempts,
            operations,
            duration,
            retries,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    DeezerSearch,
    DeezerImport,
    BookSearch,
    BookImport,
    Lyrics,
    Catalog,
    Click,
    OidcCheck,
    OidcAuth,
    Models(Provider),
    Text(Provider),
    OpenAiImage,
    GoogleImage,
}

impl Operation {
    fn request(self) -> Request {
        let (service, operation) = match self {
            Self::DeezerSearch => ("deezer", "search"),
            Self::DeezerImport => ("deezer", "import"),
            Self::BookSearch => ("openlibrary", "search"),
            Self::BookImport => ("openlibrary", "import"),
            Self::Lyrics => ("lrclib", "search"),
            Self::Catalog => ("radio_browser", "catalog"),
            Self::Click => ("radio_browser", "click"),
            Self::OidcCheck => ("oidc", "check"),
            Self::OidcAuth => ("oidc", "other"),
            Self::Models(provider) => (provider.as_str(), "check"),
            Self::Text(provider) => (provider.as_str(), "text"),
            Self::OpenAiImage => ("openai", "image"),
            Self::GoogleImage => ("google", "image"),
        };
        Request { service, operation }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    Empty,
    Network,
    Timeout,
    RateLimit,
    ClientError,
    ServerError,
    Invalid,
    Cancelled,
    Other,
}

impl Outcome {
    pub fn transport(timeout: bool) -> Self {
        if timeout {
            Self::Timeout
        } else {
            Self::Network
        }
    }

    pub fn http(status: u16) -> Self {
        match status {
            200..=299 => Self::Ok,
            429 => Self::RateLimit,
            400..=499 => Self::ClientError,
            500..=599 => Self::ServerError,
            _ => Self::Other,
        }
    }

    fn result(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Empty => "empty",
            Self::Network => "network",
            Self::Timeout => "timeout",
            Self::RateLimit => "rate_limit",
            Self::ClientError => "client_error",
            Self::ServerError => "server_error",
            Self::Invalid => "invalid",
            Self::Cancelled => "cancelled",
            Self::Other => "other",
        }
    }

    fn reason(self) -> &'static str {
        match self {
            Self::Network | Self::Timeout | Self::RateLimit => self.result(),
            Self::ServerError => "server",
            _ => "other",
        }
    }
}

/// A call dropped in flight or during backoff is cancelled. Creating a call
/// without dispatch (for example a disabled provider) records nothing.
pub struct Call {
    operation: Operation,
    active: Option<Instant>,
    outcome: Option<Outcome>,
    waiting: bool,
}

impl Call {
    pub fn new(operation: Operation) -> Self {
        Self {
            operation,
            active: None,
            outcome: None,
            waiting: false,
        }
    }

    pub fn operation(&self) -> Operation {
        self.operation
    }

    /// Begin an attempt, returning the reason for a repeat dispatch.
    pub fn start(&mut self) -> Option<Outcome> {
        debug_assert!(self.active.is_none());
        let previous = self.outcome.take();
        if let Some(result) = previous {
            metrics()
                .providers
                .retries
                .get_or_create(&Retry {
                    service: self.operation.request().service,
                    reason: result.reason(),
                })
                .inc();
        }
        self.operation.inflight().inc();
        self.active = Some(Instant::now());
        self.waiting = false;
        previous
    }

    /// Mark a retry delay without counting a retry until the next dispatch.
    pub fn backoff(&mut self) {
        self.waiting = true;
    }

    /// Stop the attempt timer.
    pub fn end(&mut self, result: Outcome) {
        if let Some(start) = self.active.take() {
            self.operation.inflight().dec();
            metrics()
                .providers
                .duration
                .get_or_create(&self.operation.request())
                .observe(start.elapsed().as_secs_f64());
            metrics()
                .providers
                .attempts
                .get_or_create(&Attempt {
                    service: self.operation.request().service,
                    result: result.result(),
                })
                .inc();
            self.outcome = Some(result);
        }
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        self.end(Outcome::Cancelled);
        if let Some(outcome) = self.outcome {
            let result = if self.waiting {
                Outcome::Cancelled
            } else {
                outcome
            };
            self.operation.image_result(result);
            let Request { service, operation } = self.operation.request();
            metrics()
                .providers
                .operations
                .get_or_create(&Final {
                    service,
                    operation,
                    result: result.result(),
                })
                .inc();
        }
    }
}

mod access;
mod events;
mod subsonic;
mod sync;

pub use access::{AuthChannel, AuthResult, RateLimit};
pub use events::{SseEnd, Subscription};
pub use subsonic::SubsonicResult;
pub use sync::{MusicUpdate, MusicWrite};

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::{Histogram, exponential_buckets};
use prometheus_client::registry::Unit;

use super::{Domain, Metrics};

const METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Request {
    method: &'static str,
    route: Arc<str>,
    status: u16,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Route {
    method: &'static str,
    route: Arc<str>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Surface {
    api: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct End {
    api: &'static str,
    result: &'static str,
}

pub(super) struct Http {
    access: access::Access,
    events: events::Events,
    music: sync::Music,
    subsonic: subsonic::Calls,
    active: Family<Surface, Gauge>,
    ends: Family<End, Counter>,
    templates: OnceLock<HashSet<Arc<str>>>,
    unmatched: Arc<str>,
    requests: Family<Request, Counter>,
    durations: Family<Route, Histogram>,
}

impl Http {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let requests = Family::default();
        registry.register(
            "http_requests",
            "HTTP requests, by route template",
            requests.clone(),
        );
        let durations = Family::<Route, Histogram>::new_with_constructor(|| {
            Histogram::new(exponential_buckets(0.001, 2.0, 15))
        });
        registry.register_with_unit(
            "http_request_duration",
            "Time until the response starts",
            Unit::Seconds,
            durations.clone(),
        );
        let active = Family::default();
        registry.register(
            "http_handlers_active",
            "Handlers awaiting response headers",
            active.clone(),
        );
        let ends = Family::default();
        registry.register(
            "http_handler_ends",
            "Outcomes before body delivery",
            ends.clone(),
        );
        let subsonic = subsonic::Calls::default();
        registry.register(
            "subsonic_requests",
            "Logical Subsonic responses",
            subsonic.clone(),
        );
        Self {
            music: sync::Music::register(registry),
            access: access::Access::register(registry),
            events: events::Events::register(registry),
            subsonic,
            active,
            ends,
            templates: OnceLock::new(),
            unmatched: Arc::from("unmatched"),
            requests,
            durations,
        }
    }
}

impl Metrics {
    /// Freeze the route inventory once, when assembling the main router.
    /// No client input is involved in constructing the inventory.
    pub fn http_routes(&self, routes: impl Iterator<Item = String>) {
        self.http
            .templates
            .get_or_init(|| routes.map(Arc::from).collect());
    }

    /// Record the handler result once. Only known templates can become labels.
    pub fn http_request(&self, method: &str, template: &str, status: u16, took: Duration) {
        if !(100..=999).contains(&status) {
            return;
        }
        let method = METHODS
            .into_iter()
            .find(|&known| known == method)
            .unwrap_or("other");
        let route = self
            .http
            .templates
            .get()
            .and_then(|set| set.get(template))
            .unwrap_or(&self.http.unmatched);
        self.http
            .durations
            .get_or_create(&Route {
                method,
                route: Arc::clone(route),
            })
            .observe(took.as_secs_f64());
        self.http
            .requests
            .get_or_create(&Request {
                method,
                route: Arc::clone(route),
                status,
            })
            .inc();
    }
}

/// How a handler returned headers. Dropping the guard first records cancellation.
#[derive(Clone, Copy)]
pub enum HandlerEnd {
    Response,
    Timeout,
    Panic,
}

#[must_use]
pub struct Handler<'a> {
    http: &'a Http,
    active: Gauge,
    end: End,
}

impl Metrics {
    /// Start a handler. The caller's path never leaves this function.
    pub fn handler(&self, path: &str) -> Handler<'_> {
        let api = match path.split('/').nth(1) {
            Some("api") => "rest",
            Some("rest") => "subsonic",
            Some("_app") => "assets",
            _ => match path {
                "/apple-touch-icon.png"
                | "/favicon.svg"
                | "/icon-192.png"
                | "/icon-512.png"
                | "/icon-maskable-512.png"
                | "/manifest.webmanifest" => "assets",
                _ => "other",
            },
        };
        let active = self.http.active.get_or_create(&Surface { api }).clone();
        active.inc();
        Handler {
            http: &self.http,
            active,
            end: End {
                api,
                result: "cancelled",
            },
        }
    }
}

impl Handler<'_> {
    pub fn finish(mut self, end: HandlerEnd) {
        self.end.result = match end {
            HandlerEnd::Response => "response",
            HandlerEnd::Timeout => "timeout",
            HandlerEnd::Panic => "panic",
        };
    }
}

impl Drop for Handler<'_> {
    fn drop(&mut self) {
        self.active.dec();
        self.http.ends.get_or_create(&self.end).inc();
    }
}

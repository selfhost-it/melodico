//! Authentication and local throttling without credentials or client identity.
use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;

use super::{Domain, Metrics};

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Attempt {
    channel: &'static str,
    result: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Rejection {
    scope: &'static str,
}

pub(super) struct Access {
    attempts: Family<Attempt, Counter>,
    rejections: Family<Rejection, Counter>,
}

impl Access {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let attempts = Family::default();
        registry.register(
            "auth_attempts",
            "Authentication decisions",
            attempts.clone(),
        );
        let rejections = Family::default();
        registry.register(
            "rate_limit_rejections",
            "Local access limiter rejections",
            rejections.clone(),
        );
        Self {
            attempts,
            rejections,
        }
    }
}

#[derive(Clone, Copy)]
pub enum AuthChannel {
    Web,
    Session,
    Oidc,
    App,
}

#[derive(Clone, Copy)]
pub enum AuthResult {
    Ok,
    Denied,
    Limited,
    Error,
}

#[derive(Clone, Copy)]
pub enum RateLimit {
    Login,
    App,
    Api,
    Other,
}

impl Metrics {
    pub fn authentication(&self, channel: AuthChannel, result: AuthResult) {
        let channel = match channel {
            AuthChannel::Web => "web",
            AuthChannel::Session => "session",
            AuthChannel::Oidc => "oidc",
            AuthChannel::App => "app",
        };
        let result = match result {
            AuthResult::Ok => "ok",
            AuthResult::Denied => "denied",
            AuthResult::Limited => "limited",
            AuthResult::Error => "error",
        };
        self.http
            .access
            .attempts
            .get_or_create(&Attempt { channel, result })
            .inc();
    }

    pub fn rate_limited(&self, scope: RateLimit) {
        let scope = match scope {
            RateLimit::Login => "login",
            RateLimit::App => "app",
            RateLimit::Api => "api",
            RateLimit::Other => "other",
        };
        self.http
            .access
            .rejections
            .get_or_create(&Rejection { scope })
            .inc();
    }
}

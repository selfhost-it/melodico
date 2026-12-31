//! SSE subscriptions last beyond handler completion, even before the first poll.
use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::Histogram;
use prometheus_client::registry::Unit;

use super::{Domain, Metrics};

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Reason {
    reason: &'static str,
}

pub(super) struct Events {
    active: Gauge,
    duration: Histogram,
    ends: Family<Reason, Counter>,
    skipped: Counter,
}

impl Events {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let active = Gauge::default();
        registry.register("sse_active", "Open event subscriptions", active.clone());
        let duration = Histogram::new([
            0.5, 1., 2., 5., 10., 30., 60., 120., 300., 600., 1200., 1800., 3600., 7200., 14400.,
        ]);
        registry.register_with_unit(
            "sse_connection",
            "Lifetime of an event subscription",
            Unit::Seconds,
            duration.clone(),
        );
        let ends = Family::default();
        registry.register("sse_ends", "Ended event subscriptions", ends.clone());
        let skipped = Counter::default();
        registry.register(
            "sse_skipped_events",
            "Events missed by lagging receivers",
            skipped.clone(),
        );
        Self {
            active,
            duration,
            ends,
            skipped,
        }
    }
}

#[derive(Clone, Copy)]
pub enum SseEnd {
    Shutdown,
    SessionEnded,
    Error,
    Lagged(u64),
    Unknown,
}

#[must_use]
pub struct Subscription<'a> {
    events: &'a Events,
    start: Instant,
    reason: &'static str,
}

impl Metrics {
    pub fn subscribe(&self) -> Subscription<'_> {
        let events = &self.http.events;
        events.active.inc();
        Subscription {
            events,
            start: Instant::now(),
            reason: "client_left",
        }
    }
}

impl Subscription<'_> {
    pub fn finish(mut self, end: SseEnd) {
        self.reason = match end {
            SseEnd::Shutdown => "shutdown",
            SseEnd::SessionEnded => "session_ended",
            SseEnd::Error => "error",
            SseEnd::Lagged(n) => {
                self.events.skipped.inc_by(n);
                "lagged"
            }
            SseEnd::Unknown => "unknown",
        };
    }
}

impl Drop for Subscription<'_> {
    fn drop(&mut self) {
        self.events.active.dec();
        self.events
            .duration
            .observe(self.start.elapsed().as_secs_f64());
        self.events
            .ends
            .get_or_create(&Reason {
                reason: self.reason,
            })
            .inc();
    }
}

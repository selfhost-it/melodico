//! Concurrency, local waiting and finished enrichment work.
use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{
    counter::Counter, family::Family, gauge::Gauge, histogram::Histogram,
};
use prometheus_client::registry::Unit;

use super::{BOUNDS, Domain, Operation, metrics};
use crate::library::lyrics::batch::Outcome;

#[derive(Clone, PartialEq, Eq, Hash, Debug, EncodeLabelSet)]
struct Service {
    service: &'static str,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, EncodeLabelSet)]
struct Item {
    kind: &'static str,
    result: &'static str,
}

pub(super) struct Workload {
    inflight: Family<Service, Gauge>,
    throttle: Family<Service, Histogram>,
    items: Family<Item, Counter>,
}

impl Workload {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let inflight = Family::default();
        registry.register(
            "provider_inflight",
            "Provider requests in flight",
            inflight.clone(),
        );
        let throttle =
            Family::<Service, Histogram>::new_with_constructor(|| Histogram::new(BOUNDS));
        registry.register_with_unit(
            "provider_throttle",
            "Time waiting for local rate limits and cooldowns",
            Unit::Seconds,
            throttle.clone(),
        );
        let items = Family::default();
        registry.register(
            "enrichment_items",
            "Completed interactive imports and batch lyric items",
            items.clone(),
        );
        Self {
            inflight,
            throttle,
            items,
        }
    }
}

impl Operation {
    pub(super) fn inflight(self) -> Gauge {
        let service = self.request().service;
        metrics()
            .providers
            .workload
            .inflight
            .get_or_create(&Service { service })
            .clone()
    }

    /// Keep a guard through one local rate-limit wait, including cancellation.
    pub fn throttle(self) -> Throttle {
        Throttle {
            service: Service {
                service: self.request().service,
            },
            start: Instant::now(),
        }
    }
}

#[must_use]
pub struct Throttle {
    service: Service,
    start: Instant,
}

impl Drop for Throttle {
    fn drop(&mut self) {
        metrics()
            .providers
            .workload
            .throttle
            .get_or_create(&self.service)
            .observe(self.start.elapsed().as_secs_f64());
    }
}

fn item(kind: &'static str, result: &'static str) {
    metrics()
        .providers
        .workload
        .items
        .get_or_create(&Item { kind, result })
        .inc();
}

/// Only persisted outcomes are terminal. A paused or failed batch can
/// continue with the same item on another run.
pub fn lyrics_checkpoint(outcome: Outcome) {
    item(
        "lyrics",
        match outcome {
            Outcome::Synced | Outcome::Plain | Outcome::Instrumental => "ok",
            Outcome::Missing | Outcome::Unusable => "empty",
            Outcome::Kept | Outcome::Skipped => "skipped",
        },
    );
}

pub enum CoverChoice {
    Skipped,
    Imported,
    NoOffer,
    Failed,
}

impl CoverChoice {
    pub fn record(self) {
        item(
            "cover",
            match self {
                Self::Skipped => "skipped",
                Self::Imported => "ok",
                Self::NoOffer => "empty",
                Self::Failed => "failed",
            },
        );
    }
}

/// Count one interactive import, including all of its local lookups,
/// outbound requests and final write.
pub async fn metadata_import<T, E>(work: impl Future<Output = Result<T, E>>) -> Result<T, E> {
    struct Import(&'static str);

    impl Drop for Import {
        fn drop(&mut self) {
            item("metadata", self.0);
        }
    }

    let mut import = Import("cancelled");
    let result = work.await;
    import.0 = if result.is_ok() { "ok" } else { "failed" };
    result
}

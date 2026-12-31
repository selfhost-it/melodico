use std::sync::Mutex;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{counter::Counter, family::Family, gauge::Gauge};

use super::{Domain, LibraryKind, Metrics};
use crate::metrics::metrics;

const STATES: [&str; 7] = [
    "unconfigured",
    "unknown",
    "accessible",
    "empty",
    "too_many_missing",
    "partial",
    "unavailable",
];

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Root {
    library: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct State {
    library: &'static str,
    state: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Stop {
    library: &'static str,
    reason: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Batch {
    result: &'static str,
}

#[derive(Default)]
pub(super) struct Access {
    update: Mutex<()>,
    state: Family<State, Gauge>,
    stops: Family<Stop, Counter>,
    batches: Family<Batch, Counter>,
    checked: Family<Root, Gauge>,
}

impl Access {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let access = Self::default();
        registry.register(
            "library_access",
            "Latest library access state",
            access.state.clone(),
        );
        registry.register(
            "library_guard_stops",
            "Scans stopped to protect existing content",
            access.stops.clone(),
        );
        registry.register(
            "watcher_batches",
            "Debounced watcher dispatch attempts",
            access.batches.clone(),
        );
        registry.register_with_unit(
            "library_last_check_timestamp",
            "Latest library access check since the Unix epoch",
            prometheus_client::registry::Unit::Seconds,
            access.checked.clone(),
        );
        access
    }
}

impl LibraryKind {
    pub fn configured(self, enabled: bool) {
        self.update_access(if enabled { "unknown" } else { "unconfigured" }, 0);
    }

    pub fn access(self, state: &'static str) {
        self.update_access(state, jiff::Timestamp::now().as_second());
    }

    fn update_access(self, current: &'static str, timestamp: i64) {
        if !STATES.contains(&current) {
            return;
        }
        let access = &metrics().library.access;
        let library = self.label();
        let _guard = access
            .update
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for state in STATES {
            access
                .state
                .get_or_create(&State { library, state })
                .set(i64::from(state == current));
        }
        access
            .checked
            .get_or_create(&Root { library })
            .set(timestamp);
    }

    pub fn stopped(self, reason: &'static str) {
        if matches!(
            reason,
            "empty" | "too_many_missing" | "partial" | "unavailable"
        ) {
            self.access(reason);
            metrics()
                .library
                .access
                .stops
                .get_or_create(&Stop {
                    library: self.label(),
                    reason,
                })
                .inc();
        }
    }
}

impl Metrics {
    pub fn watcher_batch(&self, result: &'static str) {
        if matches!(result, "scheduled" | "merged" | "ignored" | "error") {
            self.library
                .access
                .batches
                .get_or_create(&Batch { result })
                .inc();
        }
    }
}

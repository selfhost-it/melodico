use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{counter::Counter, family::Family, gauge::Gauge};

use super::{Domain, Metrics};

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Outcome {
    result: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Reason {
    reason: &'static str,
}

#[derive(Default)]
pub(super) struct Catalog {
    stations: Gauge,
    pages: Family<Outcome, Counter>,
    entries: Family<Outcome, Counter>,
    rejections: Family<Reason, Counter>,
    failovers: Family<Reason, Counter>,
}

impl Catalog {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let catalog = Self::default();
        registry.register(
            "radio_catalog_stations",
            "Published stations in the radio catalog",
            catalog.stations.clone(),
        );
        registry.register(
            "radio_catalog_pages",
            "Logical radio catalog page requests",
            catalog.pages.clone(),
        );
        registry.register(
            "radio_catalog_entries",
            "Candidate station classifications",
            catalog.entries.clone(),
        );
        registry.register(
            "radio_catalog_rejections",
            "Radio catalog publication refusals",
            catalog.rejections.clone(),
        );
        registry.register(
            "radio_catalog_failovers",
            "Switches to another catalog upstream",
            catalog.failovers.clone(),
        );
        catalog
    }
}

impl Metrics {
    pub fn catalog_stations(&self, count: u64) {
        self.library
            .catalog
            .stations
            .set(i64::try_from(count).unwrap_or(i64::MAX));
    }

    pub fn catalog_page(&self, result: &'static str) {
        if matches!(result, "ok" | "empty" | "error") {
            self.library
                .catalog
                .pages
                .get_or_create(&Outcome { result })
                .inc();
        }
    }

    pub(crate) fn catalog_entry(&self, result: &'static str) {
        self.library
            .catalog
            .entries
            .get_or_create(&Outcome { result })
            .inc();
    }

    pub fn catalog_rejected(&self, reason: &'static str) {
        if matches!(reason, "empty" | "shrink" | "invalid" | "other") {
            self.library
                .catalog
                .rejections
                .get_or_create(&Reason { reason })
                .inc();
        }
    }

    pub fn catalog_failover(&self, reason: &'static str) {
        if matches!(reason, "timeout" | "network" | "invalid" | "other") {
            self.library
                .catalog
                .failovers
                .get_or_create(&Reason { reason })
                .inc();
        }
    }
}

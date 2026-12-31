mod access;
mod archives;
mod catalog;
mod collection;
mod jobs;
pub use collection::CollectionHistory;
mod scans;
pub use scans::{LibraryKind, ScanTimer};

use std::time::Duration;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::histogram::{Histogram, exponential_buckets};
use prometheus_client::registry::Unit;

use super::{Domain, Metrics};

const JOBS: [&str; 7] = [
    "scan",
    "library_transfer",
    "restore",
    "backup",
    "export",
    "radio_catalog",
    "lyrics_batch",
];
const CHANGES: [&str; 6] = ["added", "changed", "moved", "missing", "removed", "failed"];

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Kind {
    kind: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct ScanScope {
    scope: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct TrackChange {
    change: &'static str,
}

pub(super) struct Library {
    archives: archives::Archives,
    catalog: catalog::Catalog,
    scans: scans::Scans,
    access: access::Access,
    collection: collection::Collection,
    jobs: jobs::Jobs,
    jobs_failed: Family<Kind, Counter>,
    durations: Family<ScanScope, Histogram>,
    tracks: Family<TrackChange, Counter>,
}

impl Library {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let jobs_failed = Family::default();
        registry.register("jobs_failed", "Jobs that ended failed", jobs_failed.clone());
        let durations = Family::<ScanScope, Histogram>::new_with_constructor(|| {
            Histogram::new(exponential_buckets(0.1, 2.0, 15))
        });
        registry.register_with_unit(
            "scan_duration",
            "Scans that ended well, by scope",
            Unit::Seconds,
            durations.clone(),
        );
        let tracks = Family::default();
        registry.register(
            "scan_tracks",
            "Tracks the scans found changed, by change",
            tracks.clone(),
        );
        Self {
            archives: archives::Archives::register(registry),
            catalog: catalog::Catalog::register(registry),
            scans: scans::Scans::register(registry),
            access: access::Access::register(registry),
            collection: collection::Collection::register(registry),
            jobs: jobs::Jobs::register(registry),
            jobs_failed,
            durations,
            tracks,
        }
    }
}

impl Metrics {
    /// Record a registered job that reached the failed state.
    pub fn job_failed(&self, kind: &str) {
        if let Some(kind) = JOBS.into_iter().find(|&known| known == kind) {
            self.library.jobs_failed.get_or_create(&Kind { kind }).inc();
        }
    }

    /// The duration and changes reported by one successful music scan.
    pub fn scan(&self, scope: &'static str, took: Duration, changes: &[(&'static str, u64)]) {
        if !matches!(scope, "full" | "partial") {
            return;
        }
        self.library
            .durations
            .get_or_create(&ScanScope { scope })
            .observe(took.as_secs_f64());
        for &(change, count) in changes {
            if CHANGES.contains(&change) {
                self.library
                    .tracks
                    .get_or_create(&TrackChange { change })
                    .inc_by(count);
            }
        }
    }
}

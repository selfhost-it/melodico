use std::path::Path;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{
    counter::Counter,
    family::Family,
    gauge::Gauge,
    histogram::{Histogram, exponential_buckets},
};
use prometheus_client::registry::Unit;

use super::{Domain, Kind, Metrics};

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Outcome {
    result: &'static str,
}

pub(super) struct Archives {
    snapshots: Gauge,
    latest: Gauge,
    size: Gauge,
    verifications: Family<Outcome, Counter>,
    applications: Family<Outcome, Counter>,
    exports: Family<Kind, Histogram>,
}

impl Archives {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let archives = Self {
            snapshots: Gauge::default(),
            latest: Gauge::default(),
            size: Gauge::default(),
            verifications: Family::default(),
            applications: Family::default(),
            exports: Family::<Kind, Histogram>::new_with_constructor(|| {
                Histogram::new(exponential_buckets(1024.0, 4.0, 13))
            }),
        };
        registry.register(
            "backup_snapshots",
            "Readable snapshots passing inventory checks",
            archives.snapshots.clone(),
        );
        registry.register_with_unit(
            "backup_latest_timestamp",
            "Latest available snapshot since the Unix epoch",
            Unit::Seconds,
            archives.latest.clone(),
        );
        registry.register_with_unit(
            "backup_latest",
            "Latest available snapshot size",
            Unit::Bytes,
            archives.size.clone(),
        );
        registry.register(
            "backup_verifications",
            "Snapshot validation results",
            archives.verifications.clone(),
        );
        registry.register(
            "restore_applications",
            "Pending restore installations at startup",
            archives.applications.clone(),
        );
        registry.register_with_unit(
            "export",
            "Completed archive size",
            Unit::Bytes,
            archives.exports.clone(),
        );
        archives
    }
}

impl Metrics {
    /// Bounded to the backup directory. No SQL or verification on scrape.
    pub(crate) async fn inventory(&self, dir: &Path) {
        let dir = dir.to_owned();
        if let Ok(Ok((count, timestamp, bytes))) =
            tokio::task::spawn_blocking(move || crate::backup::inventory(&dir)).await
        {
            let archives = &self.library.archives;
            archives.snapshots.set(count);
            archives.latest.set(timestamp);
            archives.size.set(bytes);
        }
    }

    pub(crate) fn verified(&self, result: &'static str) {
        self.library
            .archives
            .verifications
            .get_or_create(&Outcome { result })
            .inc();
    }

    pub(crate) fn applied(&self, success: bool) {
        let result = if success { "ok" } else { "error" };
        self.library
            .archives
            .applications
            .get_or_create(&Outcome { result })
            .inc();
    }

    pub(crate) async fn archived(&self, kind: &'static str, file: &Path) {
        if let Ok(info) = tokio::fs::metadata(file).await {
            #[allow(clippy::cast_precision_loss)] // Histogram buckets are powers of four.
            self.library
                .archives
                .exports
                .get_or_create(&Kind { kind })
                .observe(info.len() as f64);
        }
    }
}

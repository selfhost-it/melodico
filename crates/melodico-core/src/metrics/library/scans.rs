use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{
    counter::Counter,
    family::Family,
    gauge::Gauge,
    histogram::{Histogram, exponential_buckets},
};
use prometheus_client::registry::Unit;

use super::{Domain, Kind, Metrics};
use crate::db::Db;
use crate::metrics::metrics;

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Scan {
    library: &'static str,
    scope: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Phase {
    library: &'static str,
    phase: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct ResultLabel {
    library: &'static str,
    result: &'static str,
}

pub(super) struct Scans {
    enabled: AtomicBool,
    duration: Family<Scan, Histogram>,
    outcomes: Family<ResultLabel, Counter>,
    phases: Family<Phase, Histogram>,
    files: Family<ResultLabel, Counter>,
    items: Family<Kind, Gauge>,
}

fn buckets() -> Histogram {
    Histogram::new(exponential_buckets(0.1, 2.0, 15))
}

impl Scans {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let scans = Self {
            enabled: AtomicBool::new(false),
            duration: Family::<Scan, Histogram>::new_with_constructor(buckets),
            outcomes: Family::default(),
            phases: Family::<Phase, Histogram>::new_with_constructor(buckets),
            files: Family::default(),
            items: Family::default(),
        };
        registry.register_with_unit(
            "library_scan",
            "All library scan durations",
            Unit::Seconds,
            scans.duration.clone(),
        );
        registry.register(
            "library_scan_runs",
            "Library scans by outcome",
            scans.outcomes.clone(),
        );
        registry.register_with_unit(
            "scan_phase",
            "Library scan phase durations",
            Unit::Seconds,
            scans.phases.clone(),
        );
        registry.register(
            "scan_files",
            "Files processed by library scans",
            scans.files.clone(),
        );
        registry.register(
            "library_items",
            "Items in the published library",
            scans.items.clone(),
        );
        scans
    }
}

#[derive(Clone, Copy)]
pub enum LibraryKind {
    Music,
    Audiobook,
}

impl LibraryKind {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Audiobook => "audiobook",
        }
    }

    pub fn scan(self, full: bool) -> ScanTimer {
        ScanTimer {
            label: Scan {
                library: self.label(),
                scope: if full { "full" } else { "partial" },
            },
            start: Instant::now(),
            result: "failed",
        }
    }

    #[must_use]
    pub fn phase(self, phase: &'static str) -> impl Drop {
        PhaseTimer {
            label: Phase {
                library: self.label(),
                phase,
            },
            start: Instant::now(),
        }
    }

    pub fn files(self, result: &'static str, count: usize) {
        if count > 0 && matches!(result, "read" | "reused" | "updated" | "missing" | "failed") {
            metrics()
                .library
                .scans
                .files
                .get_or_create(&ResultLabel {
                    library: self.label(),
                    result,
                })
                .inc_by(u64::try_from(count).unwrap_or(u64::MAX));
        }
    }

    /// Refresh just this library after successful publication.
    pub async fn published(self, db: &Db) {
        let scans = &metrics().library.scans;
        if !scans.enabled.load(Ordering::Relaxed) {
            return;
        }
        let set = |kind, count| {
            scans.items.get_or_create(&Kind { kind }).set(count);
        };
        match self {
            Self::Music => {
                if let Ok(summary) = crate::library::summary(db).await {
                    set("track", summary.tracks);
                    set("album", summary.albums);
                    set("artist", summary.artists);
                }
            }
            Self::Audiobook => {
                if let Ok((books, files)) = sqlx::query_as::<_, (i64, i64)>(
                    "SELECT (SELECT count(*) FROM audiobooks WHERE missing_since IS NULL),
                    count(*) FROM audiobook_files f JOIN audiobooks b ON b.id=f.book_id
                    WHERE b.missing_since IS NULL",
                )
                .fetch_one(db.read())
                .await
                {
                    set("audiobook", books);
                    set("book_file", files);
                }
            }
        }
    }
}

impl Metrics {
    /// Enable aggregate reads only for a server with monitoring configured.
    pub async fn observe_libraries(&self, db: &Db) {
        self.library.scans.enabled.store(true, Ordering::Relaxed);
        LibraryKind::Music.published(db).await;
        LibraryKind::Audiobook.published(db).await;
    }
}

pub struct ScanTimer {
    label: Scan,
    start: Instant,
    result: &'static str,
}

impl ScanTimer {
    pub fn finish(mut self, result: &'static str) {
        if matches!(result, "ok" | "failed" | "cancelled" | "guard") {
            self.result = result;
        }
    }
}

impl Drop for ScanTimer {
    fn drop(&mut self) {
        let scans = &metrics().library.scans;
        scans
            .duration
            .get_or_create(&self.label)
            .observe(self.start.elapsed().as_secs_f64());
        scans
            .outcomes
            .get_or_create(&ResultLabel {
                library: self.label.library,
                result: self.result,
            })
            .inc();
    }
}

struct PhaseTimer {
    label: Phase,
    start: Instant,
}

impl Drop for PhaseTimer {
    fn drop(&mut self) {
        if matches!(self.label.phase, "walk" | "read" | "write" | "publish") {
            metrics()
                .library
                .scans
                .phases
                .get_or_create(&self.label)
                .observe(self.start.elapsed().as_secs_f64());
        }
    }
}

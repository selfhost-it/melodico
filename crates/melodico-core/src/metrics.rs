//! Prometheus metrics. Each part of melodico records into [`metrics()`]; with `metrics.enabled`, the
//! server serves them on `metrics.listen`, for Prometheus to pull. Nothing is sent anywhere. See
//! docs/metrics.md.

use std::sync::LazyLock;
use std::time::Duration;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::encoding::text::encode;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::{Histogram, exponential_buckets};
use prometheus_client::registry::{Registry, Unit};

use crate::db::Db;

/// The methods with series of their own; any other counts as `other`, so a client cannot add series.
const METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

/// The content type of [`Metrics::render`].
pub const CONTENT_TYPE: &str = "application/openmetrics-text; version=1.0.0; charset=utf-8";

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Request {
    method: &'static str,
    route: String,
    status: String,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Route {
    method: &'static str,
    route: String,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Kind {
    kind: String,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Connections {
    pool: &'static str,
    state: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Pool {
    pool: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct ScanScope {
    scope: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct TrackChange {
    change: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Cache {
    cache: &'static str,
}

/// The metrics of melodico.
pub struct Metrics {
    registry: Registry,
    requests: Family<Request, Counter>,
    durations: Family<Route, Histogram>,
    jobs_failed: Family<Kind, Counter>,
    connections: Family<Connections, Gauge>,
    connections_max: Family<Pool, Gauge>,
    scan_durations: Family<ScanScope, Histogram>,
    scan_tracks: Family<TrackChange, Counter>,
    streams: Gauge,
    transcodes: Gauge,
    caches: Family<Cache, Gauge>,
}

/// The metrics of this process.
pub fn metrics() -> &'static Metrics {
    static METRICS: LazyLock<Metrics> = LazyLock::new(Metrics::new);
    &METRICS
}

impl Metrics {
    fn new() -> Self {
        let mut registry = Registry::with_prefix("melodico");
        let requests = Family::default();
        registry.register(
            "http_requests",
            "HTTP requests, by route template",
            requests.clone(),
        );
        // From 1 ms to 16 s.
        let durations = Family::<Route, Histogram>::new_with_constructor(|| {
            Histogram::new(exponential_buckets(0.001, 2.0, 15))
        });
        registry.register_with_unit(
            "http_request_duration",
            "Time until the response starts",
            Unit::Seconds,
            durations.clone(),
        );
        let jobs_failed = Family::default();
        registry.register("jobs_failed", "Jobs that ended failed", jobs_failed.clone());
        let connections = Family::default();
        registry.register(
            "db_connections",
            "Open database connections; at the pool's max, queries wait",
            connections.clone(),
        );
        let connections_max = Family::default();
        registry.register(
            "db_connections_max",
            "The most connections of the pool",
            connections_max.clone(),
        );
        // From 0.1 s to about 27 minutes.
        let scan_durations = Family::<ScanScope, Histogram>::new_with_constructor(|| {
            Histogram::new(exponential_buckets(0.1, 2.0, 15))
        });
        registry.register_with_unit(
            "scan_duration",
            "Scans that ended well, by scope",
            Unit::Seconds,
            scan_durations.clone(),
        );
        let scan_tracks = Family::default();
        registry.register(
            "scan_tracks",
            "Tracks the scans found changed, by change",
            scan_tracks.clone(),
        );
        let streams = Gauge::default();
        registry.register(
            "streams_active",
            "Audio streams being sent",
            streams.clone(),
        );
        let transcodes = Gauge::default();
        registry.register(
            "transcodes_active",
            "ffmpeg transcodes running",
            transcodes.clone(),
        );
        let caches = Family::default();
        registry.register_with_unit(
            "cache",
            "Bytes the caches on disk take",
            Unit::Bytes,
            caches.clone(),
        );
        Self {
            registry,
            requests,
            durations,
            jobs_failed,
            connections,
            connections_max,
            scan_durations,
            scan_tracks,
            streams,
            transcodes,
            caches,
        }
    }

    /// An HTTP request that got its response. `route` is the route template
    /// (`/api/items/{id}`), never the path, so values from users stay out and the series stay few.
    pub fn http_request(&self, method: &str, route: &str, status: u16, took: Duration) {
        let method = METHODS
            .into_iter()
            .find(|&known| known == method)
            .unwrap_or("other");
        let route = route.to_owned();
        self.durations
            .get_or_create(&Route {
                method,
                route: route.clone(),
            })
            .observe(took.as_secs_f64());
        self.requests
            .get_or_create(&Request {
                method,
                route,
                status: status.to_string(),
            })
            .inc();
    }

    /// A job of `kind` that ended failed.
    pub fn job_failed(&self, kind: &str) {
        self.jobs_failed
            .get_or_create(&Kind {
                kind: kind.to_owned(),
            })
            .inc();
    }

    /// A scan that ended well: its `scope` (`full` or `partial`), how long it took, and the
    /// tracks of each `change` (`added`, `changed`…). The labels are the scanner's constants.
    pub fn scan(&self, scope: &'static str, took: Duration, changes: &[(&'static str, u64)]) {
        self.scan_durations
            .get_or_create(&ScanScope { scope })
            .observe(took.as_secs_f64());
        for &(change, count) in changes {
            self.scan_tracks
                .get_or_create(&TrackChange { change })
                .inc_by(count);
        }
    }

    /// An audio stream that starts: it counts as active until the returned guard drops.
    pub fn stream(&self) -> ActiveStream {
        self.streams.inc();
        ActiveStream(self.streams.clone())
    }

    /// A transcode that starts: it counts as active until the returned guard drops.
    pub fn transcode(&self) -> ActiveStream {
        self.transcodes.inc();
        ActiveStream(self.transcodes.clone())
    }

    /// The cache `cache` (`images`) takes `bytes` on disk now.
    pub fn cache_bytes(&self, cache: &'static str, bytes: u64) {
        self.caches
            .get_or_create(&Cache { cache })
            .set(i64::try_from(bytes).unwrap_or(i64::MAX));
    }

    /// The metrics in the `OpenMetrics` text format, with the connections of `db` as they are now.
    pub fn render(&self, db: &Db) -> String {
        for (pool, connections) in db.pools() {
            let open = i64::from(connections.size());
            let idle = i64::try_from(connections.num_idle()).unwrap_or(i64::MAX);
            for (state, count) in [("idle", idle), ("busy", (open - idle).max(0))] {
                self.connections
                    .get_or_create(&Connections { pool, state })
                    .set(count);
            }
            let max = connections.options().get_max_connections();
            self.connections_max
                .get_or_create(&Pool { pool })
                .set(i64::from(max));
        }
        let mut text = String::new();
        encode(&mut text, &self.registry).expect("metrics encode into a String");
        text
    }
}

/// An active audio stream of [`Metrics::stream`] or transcode of [`Metrics::transcode`]: it ends
/// when dropped.
#[derive(Debug)]
pub struct ActiveStream(Gauge);

impl Drop for ActiveStream {
    fn drop(&mut self) {
        self.0.dec();
    }
}

#[cfg(test)]
mod tests;

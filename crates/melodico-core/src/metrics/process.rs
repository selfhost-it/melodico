use std::time::{Duration, SystemTime, UNIX_EPOCH};

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::{Histogram, exponential_buckets};
use prometheus_client::registry::Unit;

use super::{Domain, Metrics};

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Build {
    version: &'static str,
}

pub(super) struct Runtime {
    delay: Histogram,
    missed: Counter,
}

pub(super) fn register(registry: &mut Domain<'_>) -> Runtime {
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let start = Gauge::<i64>::default();
    start.set(i64::try_from(started.as_secs()).unwrap_or(i64::MAX));
    registry.register_with_unit(
        "process_start_time",
        "Process start time since the Unix epoch",
        Unit::Seconds,
        start,
    );

    let build = Family::<Build, Gauge>::default();
    build
        .get_or_create(&Build {
            version: env!("CARGO_PKG_VERSION"),
        })
        .set(1);
    registry.register("build_info", "Public version of the running server", build);

    let delay = Histogram::new(exponential_buckets(0.001, 2.0, 15));
    registry.register_with_unit(
        "runtime_wakeup_delay",
        "Delay after the scheduled wakeup",
        Unit::Seconds,
        delay.clone(),
    );
    let missed = Counter::default();
    registry.register(
        "runtime_missed_ticks",
        "Scheduled wakeups skipped during delays",
        missed.clone(),
    );
    Runtime { delay, missed }
}

impl Metrics {
    pub fn runtime_wakeup(&self, delay: Duration, missed: u64) {
        self.runtime.delay.observe(delay.as_secs_f64());
        self.runtime.missed.inc_by(missed);
    }
}

//! Relay admission and upstream behavior. Downstream audio uses the shared
//! delivery observer.
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{
    counter::Counter, family::Family, gauge::Gauge, histogram::Histogram,
};
use prometheus_client::registry::Unit;

use super::{
    Domain,
    delivery::{Api, startup},
    metrics,
};

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Admission {
    api: &'static str,
    result: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Outcome {
    result: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Cause {
    reason: &'static str,
}

// One key with no labels. Keep the read histogram dormant until data is requested.
type Unlabelled = Vec<(&'static str, &'static str)>;

pub(super) struct Radio {
    bytes: Family<Unlabelled, Counter>,
    reads: Family<Unlabelled, Histogram>,
    ends: Family<Cause, Counter>,
    icy: Family<Outcome, Counter>,
    fallback: Family<Outcome, Counter>,
    limit: Gauge,
    occupied: Gauge,
    opens: Family<Admission, Counter>,
    duration: Family<Outcome, Histogram>,
}

impl Radio {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let limit = Gauge::default();
        registry.register(
            "radio_slots_max",
            "Configured radio relay capacity",
            limit.clone(),
        );
        let occupied = Gauge::default();
        registry.register(
            "radio_slots_in_use",
            "Radio relay permits held",
            occupied.clone(),
        );
        let opens = Family::default();
        registry.register(
            "radio_opens",
            "Radio playback opening decisions",
            opens.clone(),
        );
        let duration = Family::<Outcome, Histogram>::new_with_constructor(startup);
        registry.register_with_unit(
            "radio_open",
            "Radio opening through playlist resolution",
            Unit::Seconds,
            duration.clone(),
        );
        let bytes = Family::default();
        registry.register_with_unit(
            "radio_upstream",
            "Radio response body bytes before ICY filtering",
            Unit::Bytes,
            bytes.clone(),
        );
        let reads = Family::<Unlabelled, Histogram>::new_with_constructor(startup);
        registry.register_with_unit(
            "radio_upstream_read",
            "Radio upstream reads while polled",
            Unit::Seconds,
            reads.clone(),
        );
        let ends = Family::default();
        registry.register(
            "radio_disconnects",
            "Radio relay terminal reasons",
            ends.clone(),
        );
        let icy = Family::default();
        registry.register(
            "radio_icy_blocks",
            "Processed and malformed ICY blocks",
            icy.clone(),
        );
        let fallback = Family::default();
        registry.register(
            "radio_shoutcast_fallbacks",
            "Shoutcast protocol fallback outcomes",
            fallback.clone(),
        );
        Self {
            bytes,
            reads,
            ends,
            icy,
            fallback,
            limit,
            occupied,
            opens,
            duration,
        }
    }
}

pub fn capacity(max: usize) {
    metrics()
        .radio
        .limit
        .set(i64::try_from(max).unwrap_or(i64::MAX));
}

/// Keep the gauge attached to the permit even during playlist resolution.
pub struct Slot(());

impl Slot {
    pub fn acquired() -> Self {
        metrics().radio.occupied.inc();
        Self(())
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        metrics().radio.occupied.dec();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Ok,
    Capacity,
    Timeout,
    Network,
    InvalidSource,
    Unsupported,
    Denied,
    Other,
}

impl Decision {
    fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Capacity => "capacity",
            Self::Timeout => "timeout",
            Self::Network => "network",
            Self::InvalidSource => "invalid_source",
            Self::Unsupported => "unsupported",
            Self::Denied => "denied",
            Self::Other => "other",
        }
    }
}

/// A cancellation before reaching any decision belongs to the residual class.
pub struct Opening {
    pub api: Api,
    pub result: Decision,
    start: Instant,
    playback: bool,
}

impl Opening {
    pub fn new(api: Api, playback: bool) -> Self {
        Self {
            api,
            result: Decision::Other,
            start: Instant::now(),
            playback,
        }
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        if self.playback {
            let result = self.result.label();
            let radio = &metrics().radio;
            radio
                .duration
                .get_or_create(&Outcome { result })
                .observe(self.start.elapsed().as_secs_f64());
            radio
                .opens
                .get_or_create(&Admission {
                    api: self.api.label(),
                    result,
                })
                .inc();
        }
    }
}

#[derive(Clone, Copy)]
pub enum End {
    Eof,
    Idle,
    Error,
}

/// Own one terminal decision from a successful opening to the first observed
/// station end, read error or dropped response.
pub struct Relay {
    stopping: CancellationToken,
    instruments: Option<(Counter, Histogram)>,
    ended: bool,
}

impl Relay {
    pub fn new(stopping: CancellationToken) -> Self {
        Self {
            stopping,
            instruments: None,
            ended: false,
        }
    }

    pub fn read(&mut self, took: Duration, bytes: usize) {
        let (count, delay) = self.instruments.get_or_insert_with(|| {
            let radio = &metrics().radio;
            let key = Vec::new();
            let bytes = radio.bytes.get_or_create(&key).clone();
            let reads = radio.reads.get_or_create(&key).clone();
            (bytes, reads)
        });
        count.inc_by(bytes as u64);
        delay.observe(took.as_secs_f64());
    }

    pub fn finish(&mut self, end: End) {
        self.record(match end {
            End::Eof => "eof",
            End::Idle => "idle",
            End::Error => "error",
        });
    }

    fn record(&mut self, reason: &'static str) {
        if !self.ended {
            self.ended = true;
            metrics().radio.ends.get_or_create(&Cause { reason }).inc();
        }
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.record(if self.stopping.is_cancelled() {
            "shutdown"
        } else {
            "client_left"
        });
    }
}

/// Aggregate by body chunk even for a station using tiny metadata intervals.
pub fn icy_blocks(complete: u64, malformed: u64) {
    for (result, count) in [("ok", complete), ("malformed", malformed)] {
        if count > 0 {
            metrics()
                .radio
                .icy
                .get_or_create(&Outcome { result })
                .inc_by(count);
        }
    }
}

pub fn shoutcast_fallback(accepted: bool) {
    let result = if accepted { "ok" } else { "error" };
    metrics()
        .radio
        .fallback
        .get_or_create(&Outcome { result })
        .inc();
}

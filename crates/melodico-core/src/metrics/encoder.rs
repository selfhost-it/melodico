//! Playback child lifecycle, distinct from the HTTP body and the permit.
use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::Histogram;
use prometheus_client::registry::Unit;
use tokio_util::sync::CancellationToken;

use super::{
    Domain, Metrics,
    delivery::{session, startup},
};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Profile {
    profile: &'static str,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct End {
    profile: &'static str,
    result: &'static str,
}

pub(super) struct Encoders {
    active: Family<Profile, Gauge>,
    first: Family<Profile, Histogram>,
    duration: Family<Profile, Histogram>,
    ended: Family<End, Counter>,
}

impl Encoders {
    pub(super) fn register(domain: &mut Domain<'_>) -> Self {
        let encoders = Self {
            active: Family::default(),
            first: Family::new_with_constructor(startup),
            duration: Family::new_with_constructor(session),
            ended: Family::default(),
        };
        domain.register(
            "transcode_processes_active",
            "Playback children awaiting reap",
            encoders.active.clone(),
        );
        domain.register_with_unit(
            "transcode_first_output",
            "Playback child start to first output",
            Unit::Seconds,
            encoders.first.clone(),
        );
        domain.register_with_unit(
            "transcode_process",
            "Elapsed playback child lifetime",
            Unit::Seconds,
            encoders.duration.clone(),
        );
        domain.register(
            "transcode_processes",
            "Playback child outcomes including failed starts",
            encoders.ended.clone(),
        );
        encoders
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Encoding {
    Mp3_128,
    Mp3_320,
    Opus128,
}

#[derive(Clone, Copy)]
pub enum Outcome {
    Success,
    ExitError,
    ReadError,
    NoOutput,
    SlowConsumer,
    Cancelled,
}

impl Metrics {
    /// Prepare a single spawn attempt after the permits have been acquired.
    pub fn encoder(&self, encoding: Encoding, stopping: CancellationToken) -> Encoder<'_> {
        let profile = match encoding {
            Encoding::Mp3_128 => "mp3_128",
            Encoding::Mp3_320 => "mp3_320",
            Encoding::Opus128 => "opus_128",
        };
        Encoder {
            metrics: &self.encoders,
            profile: Profile { profile },
            started: None,
            output: false,
            result: "spawn_error",
            stopping,
        }
    }
}

#[must_use]
pub struct Encoder<'a> {
    metrics: &'a Encoders,
    profile: Profile,
    started: Option<Instant>,
    output: bool,
    result: &'static str,
    stopping: CancellationToken,
}

impl Encoder<'_> {
    pub fn spawned(&mut self) {
        self.started = Some(Instant::now());
        self.metrics.active.get_or_create(&self.profile).inc();
        self.result = "cancelled";
    }

    pub fn output(&mut self) {
        if !self.output
            && let Some(start) = self.started
        {
            self.metrics
                .first
                .get_or_create(&self.profile)
                .observe(start.elapsed().as_secs_f64());
            self.output = true;
        }
    }

    /// The final input check may outlive the child.
    pub fn reaped(&mut self) {
        if let Some(start) = self.started.take() {
            self.metrics
                .duration
                .get_or_create(&self.profile)
                .observe(start.elapsed().as_secs_f64());
            self.metrics.active.get_or_create(&self.profile).dec();
        }
    }

    pub fn outcome(&mut self, outcome: Outcome) {
        self.result = match outcome {
            Outcome::Success if self.output => "success",
            Outcome::Success | Outcome::NoOutput => "no_output",
            Outcome::ExitError => "exit_error",
            Outcome::ReadError => "read_error",
            Outcome::SlowConsumer => "slow_consumer",
            Outcome::Cancelled => "cancelled",
        };
    }
}

impl Drop for Encoder<'_> {
    fn drop(&mut self) {
        self.reaped();
        let result = if self.result == "cancelled" && self.stopping.is_cancelled() {
            "shutdown"
        } else {
            self.result
        };
        self.metrics
            .ended
            .get_or_create(&End {
                profile: self.profile.profile,
                result,
            })
            .inc();
    }
}

#[cfg(test)]
mod tests;

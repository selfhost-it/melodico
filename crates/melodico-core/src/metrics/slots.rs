//! One admission per request, including cancellation during either wait.
use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::Histogram;
use prometheus_client::registry::Unit;

use super::{Domain, Metrics, delivery::startup};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Scope {
    scope: &'static str,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Decision {
    result: &'static str,
}

pub(super) struct Slots {
    max: Gauge,
    in_use: Gauge,
    waiting: Gauge,
    delay: Family<Scope, Histogram>,
    outcomes: Family<Decision, Counter>,
}

impl Slots {
    pub(super) fn register(domain: &mut Domain<'_>) -> Self {
        let slots = Self {
            max: Gauge::default(),
            in_use: Gauge::default(),
            waiting: Gauge::default(),
            delay: Family::new_with_constructor(startup),
            outcomes: Family::default(),
        };
        domain.register(
            "transcode_slots_max",
            "Available playback capacity when configured",
            slots.max.clone(),
        );
        domain.register(
            "transcode_slots_in_use",
            "Global playback permits held",
            slots.in_use.clone(),
        );
        domain.register(
            "transcode_waiting",
            "Unresolved playback permit attempts",
            slots.waiting.clone(),
        );
        domain.register_with_unit(
            "transcode_wait",
            "Time spent acquiring each playback permit",
            Unit::Seconds,
            slots.delay.clone(),
        );
        domain.register(
            "transcode_admissions",
            "Playback permit decisions",
            slots.outcomes.clone(),
        );
        slots
    }

    fn result(&self, result: &'static str) {
        self.outcomes.get_or_create(&Decision { result }).inc();
    }
}

impl Metrics {
    pub fn playback_capacity(&self, max: usize) {
        self.slots.max.set(i64::try_from(max).unwrap_or(i64::MAX));
    }

    pub fn transcode_unavailable(&self) {
        self.slots.result("unavailable");
    }

    pub fn admission(&self) -> Admission<'_> {
        self.slots.waiting.inc();
        Admission {
            slots: &self.slots,
            started: Instant::now(),
            global: false,
            result: "cancelled",
        }
    }
}

#[must_use]
pub struct Admission<'a> {
    slots: &'a Slots,
    started: Instant,
    global: bool,
    result: &'static str,
}

impl Admission<'_> {
    fn observe(&self) {
        let scope = if self.global { "global" } else { "user" };
        self.slots
            .delay
            .get_or_create(&Scope { scope })
            .observe(self.started.elapsed().as_secs_f64());
    }

    pub fn global(&mut self) {
        self.observe();
        self.global = true;
        self.started = Instant::now();
    }

    pub fn busy(mut self) {
        self.result = if self.global {
            "global_busy"
        } else {
            "user_busy"
        };
    }

    pub fn admitted(mut self) -> Permit {
        self.result = "admitted";
        self.slots.in_use.inc();
        Permit(self.slots.in_use.clone())
    }
}

impl Drop for Admission<'_> {
    fn drop(&mut self) {
        self.observe();
        self.slots.result(self.result);
        self.slots.waiting.dec();
    }
}

#[must_use]
pub struct Permit(Gauge);

impl Drop for Permit {
    fn drop(&mut self) {
        self.0.dec();
    }
}

#[cfg(test)]
mod tests;

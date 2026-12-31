use std::time::Duration;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{
    counter::Counter,
    family::Family,
    histogram::{Histogram, exponential_buckets},
};
use prometheus_client::registry::Unit;

use super::{Domain, Metrics};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Status {
    operation: &'static str,
    result: &'static str,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Timing {
    operation: &'static str,
}

#[derive(Clone, Copy)]
pub enum Operation {
    Read,
    Auto,
    Explicit,
    Reset,
    Finish,
}

#[derive(Clone, Copy)]
pub enum Outcome {
    Accepted,
    Stale,
    FileFallback,
    OtherDevice,
    Missing,
    Error,
}

impl Outcome {
    pub fn from_result<T>(result: &Result<T, crate::library::Error>) -> Self {
        match result {
            Ok(_) => Self::Accepted,
            Err(crate::library::Error::NotFound) => Self::Missing,
            Err(_) => Self::Error,
        }
    }
}

pub(super) struct Progress {
    count: Family<Status, Counter>,
    duration: Family<Timing, Histogram>,
}

impl Progress {
    pub(super) fn register(domain: &mut Domain<'_>) -> Self {
        let progress = Self {
            count: Family::default(),
            duration: Family::new_with_constructor(|| {
                Histogram::new(exponential_buckets(0.001, 2.0, 15))
            }),
        };
        domain.register(
            "audiobook_progress",
            "Book progress operations by logical outcome",
            progress.count.clone(),
        );
        domain.register_with_unit(
            "audiobook_progress",
            "Book progress operation time",
            Unit::Seconds,
            progress.duration.clone(),
        );
        progress
    }
}

impl Metrics {
    pub fn book_progress(&self, op: Operation, outcome: Outcome, elapsed: Duration) {
        let operation = match op {
            Operation::Read => "read",
            Operation::Auto => "save_auto",
            Operation::Explicit => "save_explicit",
            Operation::Reset => "reset",
            Operation::Finish => "finish",
        };
        let result = match outcome {
            Outcome::Accepted => "accepted",
            Outcome::Stale => "stale",
            Outcome::FileFallback => "file_fallback",
            Outcome::OtherDevice => "other_device",
            Outcome::Missing => "missing",
            Outcome::Error => "error",
        };
        self.book_progress
            .count
            .get_or_create(&Status { operation, result })
            .inc();
        self.book_progress
            .duration
            .get_or_create(&Timing { operation })
            .observe(elapsed.as_secs_f64());
    }
}

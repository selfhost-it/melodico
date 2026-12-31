use std::time::{Duration, Instant};

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{
    counter::Counter,
    family::Family,
    histogram::{Histogram, exponential_buckets},
};
use prometheus_client::registry::Unit;

use super::{Domain, Metrics, delivery::Api};
use crate::library::Error;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Status {
    api: &'static str,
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
    Create,
    Update,
    Delete,
}

#[derive(Clone, Copy)]
pub enum Outcome {
    Ok,
    Missing,
    Conflict,
    Error,
}

impl Outcome {
    pub fn from_result<T>(result: &Result<T, Error>) -> Self {
        match result {
            Ok(_) => Self::Ok,
            Err(Error::NotFound) => Self::Missing,
            Err(_) => Self::Error,
        }
    }
}

pub(super) struct Bookmarks {
    count: Family<Status, Counter>,
    duration: Family<Timing, Histogram>,
}

impl Bookmarks {
    pub(super) fn register(domain: &mut Domain<'_>) -> Self {
        let marks = Self {
            count: Family::default(),
            duration: Family::new_with_constructor(|| {
                Histogram::new(exponential_buckets(0.001, 2.0, 15))
            }),
        };
        domain.register(
            "bookmark_operations",
            "Bookmark operations by API and logical outcome",
            marks.count.clone(),
        );
        domain.register_with_unit(
            "bookmark_operation",
            "Bookmark operation time",
            Unit::Seconds,
            marks.duration.clone(),
        );
        marks
    }
}

impl Metrics {
    pub fn bookmark(&self, api: Api, op: Operation, outcome: Outcome, elapsed: Duration) {
        let operation = match op {
            Operation::Read => "read",
            Operation::Create => "create",
            Operation::Update => "update",
            Operation::Delete => "delete",
        };
        let result = match outcome {
            Outcome::Ok => "ok",
            Outcome::Missing => "missing",
            Outcome::Conflict => "conflict",
            Outcome::Error => "error",
        };
        self.bookmarks
            .count
            .get_or_create(&Status {
                api: api.label(),
                operation,
                result,
            })
            .inc();
        self.bookmarks
            .duration
            .get_or_create(&Timing { operation })
            .observe(elapsed.as_secs_f64());
    }

    pub async fn observe_bookmark<T>(
        &self,
        api: Api,
        op: Operation,
        work: impl Future<Output = Result<T, Error>>,
    ) -> Result<T, Error> {
        let start = Instant::now();
        let result = work.await;
        self.bookmark(api, op, Outcome::from_result(&result), start.elapsed());
        result
    }
}

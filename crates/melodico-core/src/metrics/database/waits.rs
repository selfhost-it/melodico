use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{
    counter::Counter,
    family::Family,
    histogram::{Histogram, exponential_buckets},
};
use prometheus_client::registry::Unit;

use super::{Domain, Pool};
use crate::metrics::Metrics;

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Acquisition {
    pool: &'static str,
    result: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Contention {
    pool: &'static str,
    reason: &'static str,
}

pub(super) struct Waits {
    duration: Family<Pool, Histogram>,
    outcomes: Family<Acquisition, Counter>,
    conflicts: Family<Contention, Counter>,
}

impl Waits {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let duration = Family::<Pool, Histogram>::new_with_constructor(|| {
            Histogram::new(exponential_buckets(0.001, 2.0, 15))
        });
        let outcomes = Family::default();
        let conflicts = Family::default();
        registry.register_with_unit(
            "db_acquire",
            "Database connection wait including cancellation",
            Unit::Seconds,
            duration.clone(),
        );
        registry.register(
            "db_acquires",
            "Database connection requests by outcome",
            outcomes.clone(),
        );
        registry.register(
            "db_contention",
            "Observed database contention errors",
            conflicts.clone(),
        );
        Self {
            duration,
            outcomes,
            conflicts,
        }
    }
}

struct Pending<'a> {
    waits: &'a Waits,
    start: Instant,
    pool: &'static str,
    result: &'static str,
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed().as_secs_f64();
        self.waits
            .duration
            .get_or_create(&Pool { pool: self.pool })
            .observe(elapsed);
        self.waits
            .outcomes
            .get_or_create(&Acquisition {
                pool: self.pool,
                result: self.result,
            })
            .inc();
    }
}

impl Metrics {
    pub(crate) async fn acquisition<T>(
        &self,
        pool: &'static str,
        request: impl Future<Output = sqlx::Result<T>>,
    ) -> sqlx::Result<T> {
        let mut pending = Pending {
            waits: &self.database.waits,
            start: Instant::now(),
            pool,
            result: "cancelled",
        };
        let outcome = request.await;
        pending.result = match &outcome {
            Ok(_) => "ok",
            Err(sqlx::Error::PoolClosed) => "closed",
            Err(sqlx::Error::PoolTimedOut) => "timeout",
            Err(_) => "error",
        };
        drop(pending);
        outcome.inspect_err(|error| self.conflict(pool, error))
    }

    pub(crate) fn conflict(&self, pool: &'static str, error: &sqlx::Error) {
        let reason = match error {
            sqlx::Error::PoolTimedOut => "timeout",
            // The low byte contains the primary SQLite code, even for extended errors.
            sqlx::Error::Database(db) => match db
                .code()
                .and_then(|code| code.parse::<u32>().ok())
                .map(|n| n & 255)
            {
                Some(5) => "busy",
                Some(6) => "locked",
                _ => return,
            },
            _ => return,
        };
        self.database
            .waits
            .conflicts
            .get_or_create(&Contention { pool, reason })
            .inc();
    }
}

#[cfg(test)]
mod tests;

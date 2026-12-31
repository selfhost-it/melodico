use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{
    counter::Counter,
    family::Family,
    histogram::{Histogram, exponential_buckets},
};
use prometheus_client::registry::Unit;

use super::Domain;
use crate::metrics::metrics;

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Label {
    operation: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Outcome {
    operation: &'static str,
    result: &'static str,
}

pub(super) struct Queries {
    statements: Family<Label, Histogram>,
    outcomes: Family<Outcome, Counter>,
    operations: Family<Label, Histogram>,
}

impl Queries {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let statements = Family::<Label, Histogram>::new_with_constructor(|| {
            Histogram::new(exponential_buckets(0.001, 2.0, 15))
        });
        let outcomes = Family::default();
        let operations = Family::<Label, Histogram>::new_with_constructor(|| {
            Histogram::new([
                0.025, 0.05, 0.1, 0.2, 0.4, 0.75, 1.0, 1.5, 2.0, 3.0, 5.0, 8.0, 15.0, 30.0, 60.0,
            ])
        });
        registry.register_with_unit(
            "db_query",
            "Selected statements after connection checkout",
            Unit::Seconds,
            statements.clone(),
        );
        registry.register(
            "db_queries",
            "Selected statement outcomes",
            outcomes.clone(),
        );
        registry.register_with_unit(
            "db_operation",
            "Selected database operations including connection waits",
            Unit::Seconds,
            operations.clone(),
        );
        Self {
            statements,
            outcomes,
            operations,
        }
    }
}

/// Fixed groups of selected SQL statements and operations.
#[derive(Clone, Copy)]
pub enum Sql {
    Search,
    Tracks,
    Books,
    ScanWrite,
    Progress,
    Playlist,
    RadioCatalog,
}

impl Sql {
    fn label(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::Tracks => "tracks",
            Self::Books => "books",
            Self::ScanWrite => "scan_write",
            Self::Progress => "progress",
            Self::Playlist => "playlist",
            Self::RadioCatalog => "radio_catalog",
        }
    }

    /// Keep the returned guard until the entire operation exits.
    #[must_use]
    pub fn operation(self) -> impl Drop {
        Timer {
            start: Instant::now(),
            operation: self.label(),
            statement: None,
        }
    }

    /// Time one statement on an already checked out connection through row retrieval.
    pub async fn query<T>(
        self,
        statement: impl Future<Output = sqlx::Result<T>>,
    ) -> sqlx::Result<T> {
        let mut timer = Timer {
            start: Instant::now(),
            operation: self.label(),
            statement: Some("cancelled"),
        };
        let outcome = statement.await;
        timer.statement = Some(if outcome.is_ok() { "ok" } else { "error" });
        drop(timer);
        outcome.inspect_err(|error| {
            let pool = match self {
                Self::ScanWrite | Self::Progress => "write",
                _ => "read",
            };
            metrics().conflict(pool, error);
        })
    }
}

struct Timer {
    start: Instant,
    operation: &'static str,
    statement: Option<&'static str>,
}

impl Drop for Timer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed().as_secs_f64();
        let metrics = &metrics().database.queries;
        let label = Label {
            operation: self.operation,
        };
        if let Some(result) = self.statement {
            metrics.statements.get_or_create(&label).observe(elapsed);
            metrics
                .outcomes
                .get_or_create(&Outcome {
                    operation: self.operation,
                    result,
                })
                .inc();
        } else {
            metrics.operations.get_or_create(&label).observe(elapsed);
        }
    }
}

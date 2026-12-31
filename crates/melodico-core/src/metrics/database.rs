mod files;
mod queries;
mod waits;
pub use queries::Sql;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;

use super::Domain;
use crate::db::Db;

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Connections {
    pool: &'static str,
    state: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Pool {
    pool: &'static str,
}

pub(super) struct Database {
    queries: queries::Queries,
    waits: waits::Waits,
    files: files::Files,
    connections: Family<Connections, Gauge>,
    connections_max: Family<Pool, Gauge>,
}

impl Database {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let db = Self {
            files: files::Files::register(registry),
            queries: queries::Queries::register(registry),
            waits: waits::Waits::register(registry),
            connections: Family::default(),
            connections_max: Family::default(),
        };
        registry.register(
            "db_connections",
            "Open database connections; at the pool's max, queries wait",
            db.connections.clone(),
        );
        registry.register(
            "db_connections_max",
            "The most connections of the pool",
            db.connections_max.clone(),
        );
        db
    }

    pub(super) fn refresh(&self, db: &Db) {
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
    }
}

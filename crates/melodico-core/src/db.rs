//! The SQLite database, `{data_dir}/melodico.db`: one writer connection, a pool of read-only
//! connections, migrations at open, and WAL checkpoints while idle. See docs/database.md.

mod checkpoint;
mod migrate;
#[cfg(any(test, feature = "test-util"))]
pub mod testing;

use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::available_parallelism;
use std::time::Duration;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};
use sqlx::{Sqlite, Transaction};

pub use checkpoint::CHECKPOINT_PERIOD;

/// The database file inside `data_dir`.
pub const FILE: &str = "melodico.db";

/// The database. Clones share the pools.
#[derive(Clone, Debug)]
pub struct Db {
    read: SqlitePool,
    write: SqlitePool,
    /// Calls of `write()`, to tell when the database is idle.
    writes: Arc<AtomicU64>,
}

impl Db {
    /// Opens `{data_dir}/melodico.db`, creating it if missing, and applies the migrations it lacks.
    /// Folds the names a migration added to the search index (`crate::search::sync`).
    pub async fn open(data_dir: &Path) -> Result<Self, String> {
        let db = Self::open_with(data_dir, &migrate::MIGRATOR).await?;
        let failed =
            |e: sqlx::Error| format!("{}: search index: {e}", data_dir.join(FILE).display());
        let mut tx = db.begin_write().await.map_err(failed)?;
        crate::search::sync(&mut tx).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        Ok(db)
    }

    /// `open` with other migrations, for tests.
    async fn open_with(data_dir: &Path, migrator: &Migrator) -> Result<Self, String> {
        let path = data_dir.join(FILE);
        let failed = |e: sqlx::Error| format!("{}: {e}", path.display());
        // One connection, kept open: writes queue for it, up to sqlx's acquire timeout (30 s),
        // instead of failing at once with SQLITE_BUSY.
        let write = SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(
                options(&path)
                    .create_if_missing(true)
                    .journal_mode(SqliteJournalMode::Wal),
            )
            .await
            .map_err(failed)?;
        migrate::run(&write, migrator, data_dir).await?;
        let read = SqlitePoolOptions::new()
            .max_connections(readers())
            .connect_with(options(&path).read_only(true))
            .await
            .map_err(failed)?;
        Ok(Self {
            read,
            write,
            writes: Arc::default(),
        })
    }

    /// The read-only connections. In WAL mode the writer never blocks them.
    pub fn read(&self) -> &SqlitePool {
        &self.read
    }

    /// The single writer connection: every write to the database goes through it.
    pub fn write(&self) -> &SqlitePool {
        self.writes.fetch_add(1, Ordering::Relaxed);
        &self.write
    }

    /// A write transaction that takes SQLite's write lock at once (`BEGIN IMMEDIATE`), waiting up to
    /// `busy_timeout` while another process writes. Use it for every write transaction: a deferred
    /// `BEGIN` reads first, and its first write fails with `SQLITE_BUSY_SNAPSHOT` if another process
    /// (the `sqlite3` shell, say) wrote in between.
    pub async fn begin_write(&self) -> Result<Transaction<'static, Sqlite>, sqlx::Error> {
        self.write().begin_with("BEGIN IMMEDIATE").await
    }

    /// The pools by name, for the metrics. Unlike `write()`, it does not count as a write.
    pub fn pools(&self) -> [(&'static str, &SqlitePool); 2] {
        [("read", &self.read), ("write", &self.write)]
    }

    /// Closes both pools. The last connection to close moves the WAL into the database file.
    pub async fn close(&self) {
        self.read.close().await;
        self.write.close().await;
    }
}

/// The pragmas of every connection.
fn options(path: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(path)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5))
        .pragma("temp_store", "MEMORY")
        // No memory map: each connection would map the pages it reads, and the resident memory of the
        // server would count the database once per connection. Reads go through the
        // page cache of the kernel instead.
        .pragma("mmap_size", "0")
        // 8 MiB of page cache per connection (negative: KiB).
        .pragma("cache_size", "-8192")
}

/// Read connections: one per CPU core, at least 4.
fn readers() -> u32 {
    let cores = available_parallelism().map_or(4, NonZeroUsize::get);
    u32::try_from(cores.max(4)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;

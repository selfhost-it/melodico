//! The SQLite database, `{data_dir}/melodico.db`: one writer connection, a pool of read-only
//! connections, migrations at open, and WAL checkpoints while idle. See docs/database.md.

mod checkpoint;
mod migrate;
mod pool;

pub use pool::Pool;
#[cfg(any(test, feature = "test-util"))]
pub mod testing;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};
use sqlx::{SqlSafeStr, Sqlite, Transaction};
use tokio::sync::{RwLock, Semaphore, SemaphorePermit};

pub use checkpoint::CHECKPOINT_PERIOD;

/// The database file inside `data_dir`.
pub const FILE: &str = "melodico.db";
/// Read connections. Each keeps its own page cache, so their number bounds the memory of the reads.
const READERS: u32 = 4;

pub(crate) async fn check_snapshot(conn: &mut sqlx::SqliteConnection) -> sqlx::Result<()> {
    use sqlx::migrate::Migrate;
    let applied = conn.list_applied_migrations("_sqlx_migrations").await?;
    if applied.is_empty() {
        return Err(sqlx::Error::Protocol("unrecognized backup schema".into()));
    }
    for applied in applied {
        let version = applied.version;
        let Some(known) = migrate::MIGRATOR.iter().find(|m| m.version == version) else {
            return Err(sqlx::Error::Protocol(format!(
                "backup from a newer melodico (unknown migration {version})"
            )));
        };
        if known.checksum != applied.checksum {
            return Err(sqlx::Error::Protocol(format!(
                "backup migration {version} has a different checksum"
            )));
        }
    }
    Ok(())
}

/// The database. Clones share the pools.
#[derive(Clone, Debug)]
pub struct Db {
    read: Pool,
    large_reads: Arc<Semaphore>,
    /// Serialize a single export item with changes to its selected categories.
    pub transfer_gate: Arc<tokio::sync::Mutex<()>>,
    /// Serializes changes of storage destinations with actual library file writes.
    pub(crate) storage_writes: Arc<RwLock<()>>,
    write: Pool,
    /// Calls of `write()`, to tell when the database is idle.
    writes: Arc<AtomicU64>,
}

impl Db {
    /// Opens `{data_dir}/melodico.db`, creating it if missing, and applies the migrations it lacks.
    /// Folds the names a migration added to the search index (`crate::search::sync`).
    pub async fn open(data_dir: &Path) -> Result<Self, String> {
        let (db, fresh) = Self::connect(data_dir, &migrate::MIGRATOR).await?;
        let failed =
            |e: sqlx::Error| format!("{}: search index: {e}", data_dir.join(FILE).display());
        let mut tx = db.begin_write().await.map_err(failed)?;
        // An existing server may have no accounts yet and no saved preference.
        // Never start sending playback metadata just because it was upgraded.
        if fresh {
            sqlx::query(
                r#"INSERT INTO settings (key, value) VALUES ('lyrics.mode', '"automatic"')
                   ON CONFLICT(key) DO NOTHING"#,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                format!(
                    "{}: initial lyrics setting: {e}",
                    data_dir.join(FILE).display()
                )
            })?;
        }
        crate::search::sync(&mut tx).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        Ok(db)
    }

    /// `open` with other migrations, for tests.
    #[cfg(test)]
    async fn open_with(data_dir: &Path, migrator: &Migrator) -> Result<Self, String> {
        Self::connect(data_dir, migrator).await.map(|(db, _)| db)
    }

    async fn connect(data_dir: &Path, migrator: &Migrator) -> Result<(Self, bool), String> {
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
        let fresh = migrate::run(&write, migrator, data_dir).await?;
        let read = SqlitePoolOptions::new()
            .max_connections(READERS)
            .connect_with(
                options(&path)
                    .read_only(true)
                    // 2 MiB of page cache: the rest comes from the page cache of the kernel.
                    .pragma("cache_size", "-2048"),
            )
            .await
            .map_err(failed)?;
        let db = Self {
            read: Pool::new(read, "read"),
            large_reads: Arc::new(Semaphore::new((READERS / 2) as usize)),
            write: Pool::new(write, "write"),
            writes: Arc::default(),
            storage_writes: Arc::default(),
            transfer_gate: Arc::default(),
        };
        Ok((db, fresh))
    }

    /// The read-only connections. In WAL mode the writer never blocks them.
    pub fn read(&self) -> &Pool {
        &self.read
    }

    /// Acquire before starting a multi-batch read transaction. Leave at
    /// least one reader available to other requests during long searches.
    pub(crate) async fn large_read_permit(&self) -> SemaphorePermit<'_> {
        self.large_reads.acquire().await.expect("never closed")
    }

    /// The single writer connection: every write to the database goes through it.
    pub fn write(&self) -> &Pool {
        self.writes.fetch_add(1, Ordering::Relaxed);
        &self.write
    }

    /// A write transaction that takes SQLite's write lock at once (`BEGIN IMMEDIATE`), waiting up to
    /// `busy_timeout` while another process writes. Use it for every write transaction: a deferred
    /// `BEGIN` reads first, and its first write fails with `SQLITE_BUSY_SNAPSHOT` if another process
    /// (the `sqlite3` shell, say) wrote in between.
    pub async fn begin_write(&self) -> Result<Transaction<'static, Sqlite>, sqlx::Error> {
        self.write()
            .transaction(Some("BEGIN IMMEDIATE".into_sql_str()))
            .await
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

/// The pragmas of a connection: those of the writer.
fn options(path: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(path)
        .with_regexp()
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5))
        .pragma("temp_store", "MEMORY")
        // No memory map: each connection would map the pages it reads, and the resident memory of the
        // server would count the database once per connection. Reads go through the
        // page cache of the kernel instead.
        .pragma("mmap_size", "0")
        // 8 MiB of page cache (negative: KiB); the read connections take less.
        .pragma("cache_size", "-8192")
}

#[cfg(test)]
mod tests;

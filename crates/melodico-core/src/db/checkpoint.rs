//! WAL checkpoints while the database is idle.

use std::sync::atomic::Ordering;
use std::time::Duration;

use super::Db;

/// How long the database goes without writes before a checkpoint.
pub const CHECKPOINT_PERIOD: Duration = Duration::from_secs(60);

impl Db {
    /// Every `period`, if no write started during the period and some did since the last checkpoint,
    /// copies the WAL into the database file and truncates it. Runs until dropped.
    pub async fn checkpoint_when_idle(self, period: Duration) {
        let mut seen = self.writes.load(Ordering::Relaxed);
        let mut checkpointed = None;
        loop {
            tokio::time::sleep(period).await;
            let writes = self.writes.load(Ordering::Relaxed);
            if writes == seen && checkpointed != Some(writes) {
                let done: Result<(i64, i64, i64), _> =
                    sqlx::query_as("PRAGMA wal_checkpoint(TRUNCATE)")
                        .fetch_one(&self.write)
                        .await;
                match done {
                    Ok((0, _, _)) => checkpointed = Some(writes),
                    // Busy: a reader kept part of the WAL; try again after the next idle period.
                    Ok(_) => {}
                    Err(e) => tracing::warn!(error = %e, "database checkpoint failed"),
                }
            }
            seen = writes;
        }
    }
}

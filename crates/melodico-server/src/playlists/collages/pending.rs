//! One pending batch per worker. The notification only wakes the worker when the
//! first change arrives. Later changes extend the deadline, even for the same ID.

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::{Instant, sleep_until};

const QUIET: Duration = Duration::from_secs(1);
const MOST: Duration = Duration::from_secs(10);

struct Batch {
    ids: BTreeSet<i64>,
    due: Instant,
    limit: Instant,
}

#[derive(Default)]
pub(super) struct Pending {
    batch: Mutex<Option<Batch>>,
    ready: Notify,
}

impl Pending {
    pub(super) fn schedule(&self, id: i64) {
        let mut batch = self.batch.lock().expect("no panic holds the lock");
        let now = Instant::now();
        if let Some(batch) = batch.as_mut() {
            batch.ids.insert(id);
            batch.due = (now + QUIET).min(batch.limit);
        } else {
            *batch = Some(Batch {
                ids: BTreeSet::from([id]),
                due: now + QUIET,
                limit: now + MOST,
            });
            // Notify keeps one permit even during a render or a sweep.
            self.ready.notify_one();
        }
    }

    /// Take all IDs before starting work. A concurrent change can now queue even
    /// the ID currently rendering. Never hold the lock over a wait or a render.
    pub(super) async fn next(&self) -> BTreeSet<i64> {
        self.ready.notified().await;
        loop {
            let due = {
                let mut batch = self.batch.lock().expect("no panic holds the lock");
                let due = batch.as_ref().expect("one worker per queue").due;
                if Instant::now() >= due {
                    return batch.take().expect("one worker per queue").ids;
                }
                due
            };
            sleep_until(due).await;
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.batch
            .lock()
            .unwrap()
            .as_ref()
            .map_or(0, |b| b.ids.len())
    }
}

#[cfg(test)]
mod tests;

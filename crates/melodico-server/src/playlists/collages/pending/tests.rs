use std::collections::BTreeSet;
use std::pin::pin;
use std::time::Duration;

use futures_util::poll;
use tokio::time::{Instant, advance};

use super::Pending;

#[tokio::test(start_paused = true)]
async fn even_duplicates_extend_the_quiet_period() {
    let queue = Pending::default();
    let start = Instant::now();
    queue.schedule(1);
    let mut batch = pin!(queue.next());
    assert!(poll!(&mut batch).is_pending());
    advance(Duration::from_millis(800)).await;
    queue.schedule(1);
    advance(Duration::from_millis(900)).await;
    assert!(poll!(&mut batch).is_pending());
    assert_eq!(batch.await, BTreeSet::from([1]));
    assert_eq!(start.elapsed(), Duration::from_millis(1800));
}

#[tokio::test(start_paused = true)]
async fn continuous_changes_do_not_starve_the_worker() {
    let queue = Pending::default();
    let start = Instant::now();
    let mut batch = pin!(queue.next());
    for id in 0..20 {
        queue.schedule(id);
        assert!(poll!(&mut batch).is_pending());
        advance(Duration::from_millis(500)).await;
    }
    assert_eq!(batch.await, (0..20).collect());
    assert_eq!(start.elapsed(), Duration::from_secs(10));
}

#[tokio::test(start_paused = true)]
async fn a_slow_worker_keeps_one_request_per_changed_playlist() {
    let queue = Pending::default();
    queue.schedule(1);
    let working = queue.next().await;
    for _ in 0..32 {
        for id in 1..=1024 {
            queue.schedule(id);
        }
    }
    assert_eq!(queue.len(), 1024);
    assert_eq!(working, BTreeSet::from([1]));
    // A long render used up the quiet period. The changed ID is in the next batch too.
    advance(Duration::from_secs(12)).await;
    let end = Instant::now();
    assert_eq!(queue.next().await, (1..=1024).collect());
    assert_eq!(end.elapsed(), Duration::ZERO);
    assert_eq!(queue.len(), 0);
}

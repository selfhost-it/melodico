//! One monotonic timer per enabled listener. Skip missed deadlines in constant time.
use std::time::Duration;

use tokio::time::{Instant, sleep_until};
use tokio_util::sync::CancellationToken;

const PERIOD: Duration = Duration::from_secs(1);

pub(super) async fn sample(stopping: &CancellationToken, mut observe: impl FnMut(Duration, u64)) {
    let mut due = Instant::now() + PERIOD;
    loop {
        tokio::select! {
            biased;
            () = stopping.cancelled() => return,
            () = sleep_until(due) => {
                let late = Instant::now().saturating_duration_since(due);
                let missed = late.as_secs() / PERIOD.as_secs();
                observe(late, missed);
                due += Duration::from_secs((missed + 1) * PERIOD.as_secs());
            }
        }
    }
}

#[cfg(test)]
mod tests;

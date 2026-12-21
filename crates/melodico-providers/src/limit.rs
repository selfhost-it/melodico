//! Fair sliding window shared by the external service clients.

use std::collections::VecDeque;

use tokio::sync::Mutex;
use tokio::time::{Duration, Instant, sleep_until};

#[derive(Debug)]
pub(super) struct Limiter {
    max: usize,
    window: Duration,
    sent: Mutex<VecDeque<Instant>>,
}

impl Limiter {
    pub(super) fn new(max: usize, window: Duration) -> Self {
        Self {
            max,
            window,
            sent: Mutex::default(),
        }
    }
    /// Waits until a request may go, and counts it. Waiters go in turn: the lock is fair.
    /// Cancel-safe: the oldest time leaves only after the wait, so a dropped call frees no slot.
    pub(super) async fn acquire(&self) {
        let mut sent = self.sent.lock().await;
        if sent.len() == self.max {
            let oldest = *sent.front().expect("a nonzero limit");
            sleep_until(oldest + self.window).await;
            sent.pop_front();
        }
        sent.push_back(Instant::now());
    }
}

#[cfg(test)]
mod tests;

//! The rate limit: at most [`MAX`] requests in any [`WINDOW`]. The limiter keeps the times of the
//! last `MAX` requests; one more waits until the oldest of them is `WINDOW` old.

use std::collections::VecDeque;

use tokio::sync::Mutex;
use tokio::time::{Duration, Instant, sleep_until};

/// Requests allowed in a window.
pub(super) const MAX: usize = 40;
/// The window.
pub(super) const WINDOW: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
pub(super) struct Limiter {
    sent: Mutex<VecDeque<Instant>>,
}

impl Limiter {
    /// Waits until a request may go, and counts it. Waiters go in turn: the lock is fair.
    /// Cancel-safe: the oldest time leaves only after the wait, so a dropped call frees no slot.
    pub(super) async fn acquire(&self) {
        let mut sent = self.sent.lock().await;
        if sent.len() == MAX {
            let oldest = *sent.front().expect("MAX is not 0");
            sleep_until(oldest + WINDOW).await;
            sent.pop_front();
        }
        sent.push_back(Instant::now());
    }
}

#[cfg(test)]
mod tests;

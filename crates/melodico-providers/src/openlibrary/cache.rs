//! Search answers in insertion order. Other responses belong in the archive.
use super::{Answer, Outcome};
use melodico_core::metrics::caches::{Reuse, search_evicted};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Weak};
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant};
use url::Url;

const TTL: Duration = Duration::from_secs(600);

#[derive(Default)]
pub(super) struct Cache {
    answers: VecDeque<(Url, Instant, Answer)>,
    pending: HashMap<Url, Weak<Mutex<()>>>,
}

impl Cache {
    /// Only callers for the same URL wait together. A cancelled request drops its lock too.
    pub(super) fn request_lock(&mut self, key: &Url) -> Arc<Mutex<()>> {
        if let Some(lock) = self.pending.get(key).and_then(Weak::upgrade) {
            return lock;
        }
        self.pending.retain(|_, lock| lock.strong_count() > 0);
        let lock = Arc::new(Mutex::new(()));
        self.pending.insert(key.clone(), Arc::downgrade(&lock));
        lock
    }

    pub(super) fn get(&self, key: &Url) -> Option<Answer> {
        let mut outcome = Reuse::Miss;
        let found = self.answers.iter().find_map(|(url, when, answer)| {
            if url != key {
                return None;
            }
            if when.elapsed() >= TTL {
                outcome = Reuse::Invalid;
                return None;
            }
            outcome = match answer.outcome {
                Outcome::Empty => Reuse::Negative,
                Outcome::Ok => Reuse::Hit,
                _ => Reuse::Invalid,
            };
            Some(answer.clone())
        });
        outcome.metadata();
        found
    }
    pub(super) fn insert(&mut self, key: Url, answer: Answer) {
        while self.answers.len() >= 64
            || self
                .answers
                .front()
                .is_some_and(|(_, time, _)| time.elapsed() >= TTL)
        {
            if let Some((_, time, _)) = self.answers.pop_front() {
                search_evicted(time.elapsed() >= TTL);
            }
        }
        self.answers.push_back((key, Instant::now(), answer));
    }
}

#[cfg(test)]
mod tests;

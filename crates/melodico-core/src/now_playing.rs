//! Who plays what now: one entry per web session or app key, kept in memory, that ends
//! [`TTL`] after its last update, or later for an app that sends no heartbeat. The
//! admins receive `nowplaying.changed` when the list changes (the Users page); Subsonic
//! `getNowPlaying` reads [`NowPlaying::list`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::events::{Audience, Events};

/// An entry without an update for this long has ended: the player closed or lost the network.
pub const TTL: Duration = Duration::from_secs(90);
/// How often the entries past [`TTL`] go.
pub const SWEEP: Duration = Duration::from_secs(5);

/// What the player does with the track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[schema(as = NowPlayingState)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Playing,
    Paused,
}

/// A user playing a track on a device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = NowPlayingEntry)]
pub struct Entry {
    pub user_id: i64,
    pub track_id: i64,
    pub state: State,
    /// The position in the track at the last update.
    pub position_ms: i64,
    /// "melodico web" or the name of the app.
    pub client: String,
    /// The last update, in Unix seconds.
    pub updated_at: i64,
}

/// The data of `nowplaying.changed`: every entry now.
#[derive(Serialize)]
struct Changed<'a> {
    entries: &'a [Entry],
}

/// Each entry with the instant it ends.
type Entries = HashMap<String, (Instant, Entry)>;

/// The register of what plays now. Clones share it.
#[derive(Clone)]
pub struct NowPlaying {
    entries: Arc<Mutex<Entries>>,
    events: Events,
}

impl NowPlaying {
    pub fn new(events: Events) -> Self {
        Self {
            entries: Arc::default(),
            events,
        }
    }

    /// A register whose ended entries go every [`SWEEP`], until `stopping`.
    pub fn start(events: Events, stopping: CancellationToken) -> Self {
        let register = Self::new(events);
        let sweeper = register.clone();
        tokio::spawn(async move {
            let mut ticks = tokio::time::interval(SWEEP);
            loop {
                tokio::select! {
                    () = stopping.cancelled() => return,
                    _ = ticks.tick() => sweeper.sweep(Instant::now()),
                }
            }
        });
        register
    }

    /// Sets the entry of `key` (a web session, an app key) at `now`; None removes it. The admins
    /// hear of it when an entry starts or ends, or its track or state changes: not for the position.
    pub fn set(&self, key: &str, entry: Option<Entry>, now: Instant) {
        self.set_for(key, entry, now, TTL);
    }

    /// As [`Self::set`], but the entry lasts `life` after `now`, at least [`TTL`]: a Subsonic app
    /// tells the song once, when it starts, so its entry lasts as long as the song.
    pub fn set_for(&self, key: &str, entry: Option<Entry>, now: Instant, life: Duration) {
        let mut entries = self.lock();
        let mut changed = expire(&mut entries, now);
        match entry {
            Some(entry) => {
                let same = entries.get(key).is_some_and(|(_, old)| {
                    (old.user_id, old.track_id, old.state)
                        == (entry.user_id, entry.track_id, entry.state)
                });
                changed |= !same;
                entries.insert(key.to_owned(), (now + life.max(TTL), entry));
            }
            None => changed |= entries.remove(key).is_some(),
        }
        if changed {
            self.publish(&entries);
        }
    }

    /// Removes the entries ended at `now`.
    pub fn sweep(&self, now: Instant) {
        let mut entries = self.lock();
        if expire(&mut entries, now) {
            self.publish(&entries);
        }
    }

    /// Removes the entries of the user `user_id`, whose account is gone: SQLite gives its id to the next
    /// user created, who would show as playing the old track until the entry ends.
    pub fn remove_user(&self, user_id: i64) {
        let mut entries = self.lock();
        let before = entries.len();
        entries.retain(|_, (_, entry)| entry.user_id != user_id);
        if entries.len() != before {
            self.publish(&entries);
        }
    }

    /// The entries at `now`, by user.
    pub fn list(&self, now: Instant) -> Vec<Entry> {
        let entries = self.lock();
        let mut list: Vec<Entry> = entries
            .values()
            .filter(|(ends, _)| now < *ends)
            .map(|(_, entry)| entry.clone())
            .collect();
        list.sort_by(|a, b| (a.user_id, &a.client).cmp(&(b.user_id, &b.client)));
        list
    }

    fn publish(&self, entries: &Entries) {
        let mut list: Vec<Entry> = entries.values().map(|(_, entry)| entry.clone()).collect();
        list.sort_by(|a, b| (a.user_id, &a.client).cmp(&(b.user_id, &b.client)));
        let data = Changed { entries: &list };
        self.events
            .publish("nowplaying.changed", Audience::Admins, &data);
    }

    fn lock(&self) -> MutexGuard<'_, Entries> {
        // An entry is written whole: a panic elsewhere leaves none half done.
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Removes the entries ended at `now`: true if there were any.
fn expire(entries: &mut Entries, now: Instant) -> bool {
    let before = entries.len();
    entries.retain(|_, (ends, _)| now < *ends);
    entries.len() != before
}

#[cfg(test)]
mod tests;

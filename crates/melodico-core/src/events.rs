//! Events for the clients that are connected (`GET /api/events`): each one goes to the users its
//! audience admits.

use std::sync::Arc;

use serde::Serialize;
use tokio::sync::broadcast;

/// How many events a client may fall behind. Past it, it loses the oldest; the others never wait
/// for it.
pub const CAPACITY: usize = 256;

/// Who receives an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    All,
    Admins,
    /// One user, such as the listener of a radio station.
    User(i64),
}

impl Audience {
    /// True if the user `user`, admin or not, receives the events of this audience.
    pub fn admits(self, user: i64, admin: bool) -> bool {
        match self {
            Audience::All => true,
            Audience::Admins => admin,
            Audience::User(id) => id == user,
        }
    }
}

/// An event: its name (`job.progress`, `library.changed`…), its data as JSON, its audience.
#[derive(Clone, Debug)]
pub struct Event {
    pub name: &'static str,
    pub data: Arc<str>,
    pub audience: Audience,
}

/// The channel of the events. Clones share it.
#[derive(Clone)]
pub struct Events(broadcast::Sender<Event>);

impl Default for Events {
    fn default() -> Self {
        Self(broadcast::channel(CAPACITY).0)
    }
}

impl Events {
    /// Sends an event to the clients connected now. The data is serialized once for all of them.
    pub fn publish(&self, name: &'static str, audience: Audience, data: &impl Serialize) {
        let data = match serde_json::to_string(data) {
            Ok(data) => Arc::from(data),
            Err(e) => {
                tracing::error!(event = name, error = %e, "cannot serialize the event");
                return;
            }
        };
        // An error only means that no client is connected.
        self.0
            .send(Event {
                name,
                data,
                audience,
            })
            .ok();
    }

    /// The events published from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.0.subscribe()
    }
}

#[cfg(test)]
mod tests;

//! The clicks of radio-browser: a station played counts one click on `/json/url/{uuid}`, at most once
//! an hour for each user and station, in the background. radio-browser ranks stations by
//! their clicks.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::OnceCell;
use url::Url;

use super::RadioBrowser;

/// How long a user's click on a station counts once.
pub const EVERY: Duration = Duration::from_hours(1);

/// The clicks sent to radio-browser.
pub struct Clicks {
    /// The servers to ask, or `None` for those of the DNS.
    servers: Option<Vec<Url>>,
    client: OnceCell<RadioBrowser>,
    /// When each user last clicked each station, for the last hour.
    last: Mutex<HashMap<(i64, String), Instant>>,
}

impl Clicks {
    /// Clicks sent to `servers`, or to the servers of the DNS, found at the first click.
    pub fn new(servers: Option<Vec<Url>>) -> Arc<Self> {
        Arc::new(Self {
            servers,
            client: OnceCell::new(),
            last: Mutex::default(),
        })
    }

    /// Counts a click of `user` on the station `uuid` in the background, unless the user clicked
    /// it less than an hour ago.
    pub fn count(self: &Arc<Self>, user: i64, uuid: &str) {
        // A uuid of the catalog: nothing else goes into the path.
        if uuid.is_empty() || !uuid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return;
        }
        if !self.due(user, uuid, Instant::now()) {
            return;
        }
        let (clicks, path) = (self.clone(), format!("json/url/{uuid}"));
        tokio::spawn(async move {
            let sent = match clicks.client().await {
                Ok(client) => client.get(&path, &[]).await.map(drop),
                Err(e) => Err(e),
            };
            if let Err(e) = sent {
                tracing::warn!(error = %e, "cannot count a click on radio-browser");
            }
        });
    }

    /// True if `user` did not click `uuid` in the hour before `now`; then the click counts.
    fn due(&self, user: i64, uuid: &str, now: Instant) -> bool {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        last.retain(|_, at| now.saturating_duration_since(*at) < EVERY);
        let key = (user, uuid.to_owned());
        if last.contains_key(&key) {
            return false;
        }
        last.insert(key, now);
        true
    }

    async fn client(&self) -> Result<&RadioBrowser, String> {
        self.client
            .get_or_try_init(|| async {
                match &self.servers {
                    Some(servers) => RadioBrowser::new(servers.clone()),
                    None => RadioBrowser::discover().await,
                }
            })
            .await
    }
}

#[cfg(test)]
mod tests;

//! Limits on failed sign-ins, kept in memory. After [`USER_FREE`] failures of a username within
//! [`WINDOW`], each attempt on it waits longer, up to [`MAX_DELAY`]. After [`IP_MAX`] failures from
//! an address, the address gets 429 with `Retry-After` until the oldest of them leaves the window.
//! An attempt counts as a failure from the moment it is let through until it succeeds, so attempts
//! in parallel cannot pass the limits: the address reaches [`IP_MAX`] at once, and the delays of a
//! username add up, one attempt after the other. No attempt waits more than [`MAX_DELAY`]: one
//! that would is refused with 429, so a username gets one attempt each [`MAX_DELAY`] at most,
//! however many addresses try it, and never a lock that outlasts its failures. A network that signed
//! in as the user within [`KNOWN_FOR`] is not refused but waits [`MAX_DELAY`] at most, so an attack
//! from elsewhere cannot lock the owner out.
//! The web sign-in, the change of password, the setup, the links to a new password and the keys of
//! the apps (`crate::app_auth`) count here, each with limits of its own. See docs/auth.md.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::RETRY_AFTER;
use axum::response::{IntoResponse, Response};
use melodico_core::metrics::{RateLimit, metrics};
use tokio::time::Instant;
use tracing::warn;

use crate::error::ApiError;

/// How long a failure counts.
pub const WINDOW: Duration = Duration::from_mins(15);
/// The failures of a username without delay.
pub const USER_FREE: usize = 5;
/// The failures from an address before its attempts are refused.
pub const IP_MAX: usize = 20;
/// The delay after [`USER_FREE`] failures; it doubles at each further failure.
pub const FIRST_DELAY: Duration = Duration::from_secs(1);
/// The longest wait of an attempt, well under the API timeout.
pub const MAX_DELAY: Duration = Duration::from_secs(16);
/// How long a network that signed in as a user stays known for that user.
pub const KNOWN_FOR: Duration = Duration::from_hours(30 * 24);
/// The longest part of a username used as a key: the memory of a key stays small.
const KEY_LIMIT: usize = 128;
/// Above this many keys, a failure removes those whose failures have all left the window.
const PRUNE_ABOVE: usize = 10_000;

/// The failures of the last [`WINDOW`], by username and by address. Clones share them.
#[derive(Clone, Default)]
pub struct Limits(Arc<Mutex<Failures>>);

#[derive(Default)]
struct Failures {
    users: HashMap<String, VecDeque<Instant>>,
    ips: HashMap<IpAddr, VecDeque<Instant>>,
    /// The last sign-in of each username from each network.
    known: HashMap<(String, IpAddr), Instant>,
}

/// What to do with an attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Go on after this delay, zero for most attempts. The attempt already counts as a failure:
    /// call [`Limits::succeeded`] if it succeeds.
    Wait(Duration),
    /// Refuse with 429: the address may try again after this long.
    Refuse(Duration),
}

impl Limits {
    /// The verdict on an attempt of `username` from `ip`. An attempt let through counts at once as
    /// a failure of both, under the same lock: the username at the time it may start, after the
    /// delays of the attempts before it, and the address now.
    pub fn check(&self, ip: IpAddr, username: &str) -> Verdict {
        self.check_for(ip, Some(username))
    }

    /// The verdict on an attempt from `ip` that names no user, such as the `apiKey` of an app: only
    /// the limit of the address applies.
    pub fn check_address(&self, ip: IpAddr) -> Verdict {
        self.check_for(ip, None)
    }

    fn check_for(&self, ip: IpAddr, username: Option<&str>) -> Verdict {
        let now = Instant::now();
        let mut failures = self.lock();
        if let Some(times) = failures.ips.get_mut(&network(ip)) {
            forget_old(times, now);
            if times.len() >= IP_MAX {
                let oldest = times[times.len() - IP_MAX];
                return Verdict::Refuse((oldest + WINDOW).saturating_duration_since(now));
            }
        }
        let Some(username) = username else {
            record(&mut failures.ips, network(ip), now);
            return Verdict::Wait(Duration::ZERO);
        };
        let user = key(username);
        let (count, latest) = failures.users.get_mut(&user).map_or((0, now), |times| {
            forget_old(times, now);
            (
                times.len(),
                times.back().map_or(now, |&latest| latest.max(now)),
            )
        });
        let mut start = latest + delay(count);
        if start > now + MAX_DELAY {
            let known = failures
                .known
                .get(&(user.clone(), network(ip)))
                .is_some_and(|&at| at + KNOWN_FOR > now);
            // Refused, and not counted: attempts from many addresses cannot run faster than the
            // delays. A known network waits instead, so the owner keeps a way in.
            if !known {
                return Verdict::Refuse(start - MAX_DELAY - now);
            }
            start = now + MAX_DELAY;
        }
        record(&mut failures.users, user, start);
        record(&mut failures.ips, network(ip), now);
        Verdict::Wait(start - now)
    }

    /// Clears the failures of `username` after a sign-in, and takes back the failure that its
    /// attempt from `ip` counted; the other failures of the address stay. The network of `ip`
    /// becomes known for `username`.
    pub fn succeeded(&self, ip: IpAddr, username: &str) {
        let now = Instant::now();
        let mut failures = self.lock();
        failures.users.remove(&key(username));
        if failures.known.len() > PRUNE_ABOVE {
            failures.known.retain(|_, &mut at| at + KNOWN_FOR > now);
        }
        failures.known.insert((key(username), network(ip)), now);
        // The failures of an address differ only by their time: dropping the latest keeps the count.
        if let Some(times) = failures.ips.get_mut(&network(ip)) {
            times.pop_back();
        }
    }

    /// Lets an attempt of `what` (a sign-in, a setup) for `username` from `ip` go on after its
    /// delay, or gives the 429 that refuses it. The attempt counts as a failure: call
    /// [`Limits::succeeded`] if it succeeds.
    pub(crate) async fn admit(
        &self,
        what: &str,
        ip: IpAddr,
        username: &str,
    ) -> Result<(), Response> {
        match self.check(ip, username) {
            Verdict::Refuse(retry) => {
                metrics().rate_limited(match what {
                    "sign-in" => RateLimit::Login,
                    "setup" => RateLimit::Other,
                    _ => RateLimit::Api,
                });
                warn!(
                    username = ?username,
                    client_ip = %ip,
                    "{what} refused: too many failures from this address or for this username"
                );
                Err(refusal(retry))
            }
            Verdict::Wait(delay) => {
                if !delay.is_zero() {
                    warn!(
                        username = ?username,
                        client_ip = %ip,
                        delay_seconds = delay.as_secs(),
                        "{what} slowed down: too many failures for this username"
                    );
                    tokio::time::sleep(delay).await;
                }
                Ok(())
            }
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Failures> {
        self.0.lock().expect("no panic holds the lock")
    }
}

/// The delay of an attempt on a username with `failures` recent failures.
fn delay(failures: usize) -> Duration {
    if failures < USER_FREE {
        return Duration::ZERO;
    }
    let doublings = u32::try_from(failures - USER_FREE)
        .unwrap_or(u32::MAX)
        .min(8);
    (FIRST_DELAY * 2u32.pow(doublings)).min(MAX_DELAY)
}

/// A username as a key: in lower case, as the database compares it, and at most [`KEY_LIMIT`]
/// characters.
fn key(username: &str) -> String {
    username
        .chars()
        .take(KEY_LIMIT)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// The network of an address: an IPv6 client usually holds a whole /64, so it counts as one.
fn network(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from(u128::from(v6) & (u128::MAX << 64))),
        v4 @ IpAddr::V4(_) => v4,
    }
}

/// Drops the failures that have left the window.
fn forget_old(times: &mut VecDeque<Instant>, now: Instant) {
    while times.front().is_some_and(|&time| time + WINDOW <= now) {
        times.pop_front();
    }
}

/// Adds a failure at `at` to `key`. No key keeps more than [`IP_MAX`] failures, the most that
/// counts.
fn record<K: std::hash::Hash + Eq>(map: &mut HashMap<K, VecDeque<Instant>>, key: K, at: Instant) {
    let now = Instant::now();
    if map.len() > PRUNE_ABOVE {
        map.retain(|_, times| {
            forget_old(times, now);
            !times.is_empty()
        });
    }
    let times = map.entry(key).or_default();
    forget_old(times, now);
    times.push_back(at);
    if times.len() > IP_MAX {
        times.pop_front();
    }
}

/// The 429 of an address refused for `retry`: `Retry-After` in whole seconds, rounded up.
pub(crate) fn refusal(retry: Duration) -> Response {
    let seconds = (retry.as_secs() + u64::from(retry.subsec_nanos() > 0)).max(1);
    let error = ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "too_many_attempts",
        format!("too many failed attempts: try again in {seconds} seconds"),
    );
    ([(RETRY_AFTER, seconds.to_string())], error).into_response()
}

#[cfg(test)]
mod tests;

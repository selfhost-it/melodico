//! Signs in a request of a Subsonic app, for the API of the apps: only with the
//! key of the app, never with the account password. Wrong credentials count towards limits like those
//! of the web sign-in (`crate::limits`), but kept apart from them: an app that keeps sending a revoked
//! key does not lock its user out of the web app. See docs/auth.md, "Keys for the apps".

use std::net::IpAddr;
use std::time::Duration;

use melodico_core::app_keys::{self, Refused, Use};
use melodico_core::metrics::RateLimit;
use melodico_core::metrics::{AuthChannel, AuthResult, metrics};
use tracing::warn;

pub use melodico_core::app_keys::{Credentials, Verified};

use crate::AppState;
use crate::limits::Verdict;
use crate::session::now;

/// Why an app is not signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthError {
    /// No key matches: wrong credentials, a revoked key, a disabled user, the account password.
    Wrong,
    /// The key is right, but its user no longer has the permission `app_access`.
    Forbidden,
    /// Too many failures from the address: it may try again after this long.
    TooManyAttempts(Duration),
    /// The database failed; the cause is in the logs.
    Internal,
}

/// The key, and its user, that `credentials`, sent by the app `client` (the parameter `c`) from `ip`, sign in. The
/// use is recorded with the key. Only wrong credentials count towards the limits, of the username and
/// of the address (an `apiKey` names no user, so only the address counts), and only they are slowed
/// down or refused: an app sends many requests at once, and a forgotten device with a revoked key must
/// not lock out the other apps at its address. A key of 24 letters and digits cannot be guessed, so
/// right credentials always pass.
pub async fn authenticate(
    state: &AppState,
    credentials: Credentials<'_>,
    ip: IpAddr,
    client: Option<&str>,
) -> Result<Verified, AuthError> {
    let verified = verify(state, credentials, ip, client).await;
    let result = match &verified {
        Ok(_) => AuthResult::Ok,
        Err(AuthError::Wrong | AuthError::Forbidden) => AuthResult::Denied,
        Err(AuthError::TooManyAttempts(_)) => {
            metrics().rate_limited(RateLimit::App);
            AuthResult::Limited
        }
        Err(AuthError::Internal) => AuthResult::Error,
    };
    metrics().authentication(AuthChannel::App, result);
    verified
}

async fn verify(
    state: &AppState,
    credentials: Credentials<'_>,
    ip: IpAddr,
    client: Option<&str>,
) -> Result<Verified, AuthError> {
    let username = credentials.username();
    let address = ip.to_string();
    let from = Use {
        ip: Some(&address),
        client,
        now: now(),
    };
    let verified = app_keys::verify(&state.db, &state.master_key, credentials, from)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "cannot check the key of an app");
            AuthError::Internal
        })?;
    match verified {
        Ok(key) => Ok(key),
        Err(Refused::Forbidden) => {
            warn!(username = ?username, client_ip = %ip, "app sign-in refused: no app access");
            Err(AuthError::Forbidden)
        }
        Err(Refused::Wrong) => Err(failed(state, ip, username).await),
    }
}

/// Counts wrong credentials of `username` from `ip`, and gives the error once their delay has passed.
async fn failed(state: &AppState, ip: IpAddr, username: Option<&str>) -> AuthError {
    let verdict = match username {
        Some(username) => state.app_limits.check(ip, username),
        None => state.app_limits.check_address(ip),
    };
    match verdict {
        Verdict::Refuse(retry) => {
            warn!(client_ip = %ip, "app sign-in refused: too many failures from this address");
            AuthError::TooManyAttempts(retry)
        }
        Verdict::Wait(delay) => {
            warn!(
                username = ?username,
                client_ip = %ip,
                delay_seconds = delay.as_secs(),
                "app sign-in failed: wrong credentials"
            );
            tokio::time::sleep(delay).await;
            AuthError::Wrong
        }
    }
}

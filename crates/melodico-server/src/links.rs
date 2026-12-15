//! The links to a new password: the address of a link, the errors of a link that does not work,
//! and the limits on failed uses. See docs/auth.md, "New passwords".

use std::net::IpAddr;

use axum::http::StatusCode;
use axum::response::Response;
use melodico_core::links::Unusable;

use crate::AppState;
use crate::error::ApiError;

/// The link of `token` under `path` (`/reset-password`): under `public_url`, or the
/// path alone without it, for the app to complete with its own address.
pub(crate) fn link(state: &AppState, path: &str, token: &str) -> String {
    let base = state
        .site
        .public_url
        .as_ref()
        .map_or("", |url| url.as_str().trim_end_matches('/'));
    format!("{base}{path}/{token}")
}

/// The error of a link that does not work: 404 `link_not_found`, or 410 `link_expired`,
/// or `link_used`.
pub(crate) fn unusable(why: Unusable) -> ApiError {
    let (status, code, message) = match why {
        Unusable::NotFound => (StatusCode::NOT_FOUND, "link_not_found", "no such link"),
        Unusable::Expired => (StatusCode::GONE, "link_expired", "the link has expired"),
        Unusable::Used => (StatusCode::GONE, "link_used", "the link was used already"),
    };
    ApiError::new(status, code, message)
}

/// Looks up a link of `kind` (`password link`) used from `ip` with `lookup`, within
/// the limits on failed uses: every use of a link that does not work counts against `kind` from this
/// address, as if it were a username, and against the address. `Ok(Err(429))` when the limits
/// refuse the use. No key is shared between addresses: the failures of one client never slow the
/// others down; the 256-bit secret of a token is out of reach of guesses spread over many addresses.
pub(crate) async fn admitted<T, E: std::fmt::Display>(
    state: &AppState,
    kind: &str,
    ip: IpAddr,
    lookup: impl Future<Output = Result<Result<T, Unusable>, E>>,
) -> Result<Result<T, Response>, ApiError> {
    let key = format!("{kind} {ip}");
    if let Err(refused) = state.links.admit(kind, ip, &key).await {
        return Ok(Err(refused));
    }
    match lookup.await.map_err(ApiError::internal)? {
        Ok(found) => {
            state.links.succeeded(ip, &key);
            Ok(Ok(found))
        }
        Err(why) => {
            tracing::warn!(client_ip = %ip, ?why, "{kind} refused: the link does not work");
            Err(unusable(why))
        }
    }
}

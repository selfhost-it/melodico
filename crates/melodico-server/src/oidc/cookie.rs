//! The short cookie that carries a sign-in from its start to its callback: state, nonce, PKCE
//! verifier and the page to open after it, signed with HMAC-SHA256 under a key of this run of the
//! server.

use axum::http::{HeaderMap, HeaderValue};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::session::cookie_value;

/// The name of the cookie.
pub(super) const NAME: &str = "melodico_oidc";
/// How long a sign-in may take at the provider, in seconds.
pub(super) const LIFETIME: i64 = 600;

/// A sign-in in progress.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Pending {
    pub state: String,
    pub nonce: String,
    pub pkce_verifier: String,
    /// "Remember this device".
    pub remember: bool,
    /// The page to open after the sign-in, a path of this site.
    pub next: String,
    /// Unix seconds.
    pub expires_at: i64,
}

/// `pending` as the value of the cookie: its JSON in base64url, a dot, its HMAC in base64url.
pub(super) fn seal(pending: &Pending, key: &[u8; 32]) -> String {
    let json = serde_json::to_vec(pending).expect("a pending sign-in is JSON");
    let payload = URL_SAFE_NO_PAD.encode(json);
    let tag = URL_SAFE_NO_PAD.encode(mac(key, &payload).finalize().into_bytes());
    format!("{payload}.{tag}")
}

/// The sign-in of a cookie value from [`seal`] with `key`, if it has not expired at `now`.
pub(super) fn open(value: &str, key: &[u8; 32], now: i64) -> Option<Pending> {
    let (payload, tag) = value.split_once('.')?;
    let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
    mac(key, payload).verify_slice(&tag).ok()?;
    let json = URL_SAFE_NO_PAD.decode(payload).ok()?;
    let pending: Pending = serde_json::from_slice(&json).ok()?;
    (pending.expires_at > now).then_some(pending)
}

fn mac(key: &[u8; 32], payload: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC takes a key of any length");
    mac.update(payload.as_bytes());
    mac
}

/// The value of the cookie in `headers`, if any.
pub(super) fn read(headers: &HeaderMap) -> Option<&str> {
    cookie_value(headers, NAME)
}

/// The `Set-Cookie` of `value`: sent back only to the callback, and on the redirect from the
/// provider (`SameSite=Lax`).
pub(super) fn set(value: &str, secure: bool) -> HeaderValue {
    header(&format!("{NAME}={value}; Max-Age={LIFETIME}"), secure)
}

/// The `Set-Cookie` that removes the cookie.
pub(super) fn clear(secure: bool) -> HeaderValue {
    header(&format!("{NAME}=; Max-Age=0"), secure)
}

fn header(start: &str, secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{start}; Path=/api/auth/oidc; HttpOnly; SameSite=Lax{secure}"
    ))
    .expect("a cookie is visible ASCII")
}

#[cfg(test)]
mod tests;

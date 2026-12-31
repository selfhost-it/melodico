//! Sessions of the web app: the `melodico_session` cookie, the middleware that signs a request in
//! with it, and the sign-outs that end the event streams of a user. See docs/auth.md.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Request, State};
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use melodico_core::metrics::{AuthChannel, AuthResult, metrics};
use melodico_core::sessions;
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The name of the session cookie.
pub const COOKIE_NAME: &str = "melodico_session";
/// A session records its use at most this often, in seconds.
const TOUCH_EVERY: i64 = 60;

/// The session of a signed-in request, beside its [`CurrentUser`].
#[derive(Clone, Debug)]
pub(crate) struct Session {
    /// The id of the session: the SHA-256 of its token.
    pub id: String,
    pub user_id: i64,
}

/// Now, in Unix seconds.
pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs().try_into().unwrap_or(i64::MAX))
}

/// The token in the session cookie of `headers`, if any.
pub(crate) fn token(headers: &HeaderMap) -> Option<&str> {
    cookie_value(headers, COOKIE_NAME)
}

/// The value of the cookie `name` in `headers`, if any.
pub(crate) fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| {
            let (pair_name, value) = pair.trim().split_once('=')?;
            (pair_name == name).then_some(value)
        })
}

/// The `Set-Cookie` of the session `token`: a cookie of the browser session, or with `remember`
/// one that lasts [`sessions::REMEMBER_FOR`]. `Secure` when the site is served over HTTPS.
pub(crate) fn set_cookie(token: &str, remember: bool, secure: bool) -> HeaderValue {
    let max_age = if remember {
        format!("; Max-Age={}", sessions::REMEMBER_FOR)
    } else {
        String::new()
    };
    cookie(&format!("{COOKIE_NAME}={token}{max_age}"), secure)
}

/// The `Set-Cookie` that removes the session cookie.
pub(crate) fn clear_cookie(secure: bool) -> HeaderValue {
    cookie(&format!("{COOKIE_NAME}=; Max-Age=0"), secure)
}

fn cookie(start: &str, secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{start}; Path=/; HttpOnly; SameSite=Lax{secure}"))
        .expect("a cookie is visible ASCII")
}

/// Middleware of `/api`: a request with the cookie of a session that is valid (not expired, its user
/// not disabled) gets its [`CurrentUser`] and [`Session`]; any other request goes on as anonymous. The
/// use of the session is recorded at most once a minute; then its expiry slides, and so does the
/// cookie of "Remember this device".
pub(crate) async fn authenticate(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(token) = token(request.headers()).map(str::to_owned) else {
        return next.run(request).await;
    };
    let id = sessions::id_of(&token);
    let now = now();
    let active = sessions::active(&state.db, &id, now).await;
    let result = match &active {
        Ok(Some(_)) => AuthResult::Ok,
        Ok(None) => AuthResult::Denied,
        Err(_) => AuthResult::Error,
    };
    metrics().authentication(AuthChannel::Session, result);
    let active = match active {
        Ok(Some(active)) => active,
        Ok(None) => return next.run(request).await,
        Err(e) => return ApiError::internal(e).into_response(),
    };
    let touched = now - active.last_seen_at >= TOUCH_EVERY;
    if touched
        && let Err(e) = sessions::touch(&state.db, &id, active.user_id, active.remember, now).await
    {
        tracing::warn!(error = %e, "cannot record the use of a session");
    }
    request.extensions_mut().insert(CurrentUser {
        user_id: active.user_id,
        access: active.access,
    });
    request.extensions_mut().insert(Session {
        id,
        user_id: active.user_id,
    });
    let mut response = next.run(request).await;
    if touched && active.remember && !sets_the_cookie(&response) {
        let cookie = set_cookie(&token, true, state.site.secure_context());
        response.headers_mut().append(SET_COOKIE, cookie);
    }
    response
}

/// True if `response` sets the session cookie itself (a sign-out, a new sign-in).
fn sets_the_cookie(response: &Response) -> bool {
    let start = format!("{COOKIE_NAME}=");
    response
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .any(|value| value.as_bytes().starts_with(start.as_bytes()))
}

/// What ends the open event streams of a user when a session of the user ends. The token of each
/// user is a child of the shutdown token, so the streams also end when the server stops.
#[derive(Clone)]
pub struct Signouts {
    stopping: CancellationToken,
    users: Arc<Mutex<HashMap<i64, CancellationToken>>>,
}

impl Signouts {
    pub fn new(stopping: CancellationToken) -> Self {
        Signouts {
            stopping,
            users: Arc::default(),
        }
    }

    /// The token of `user_id`: cancelled at the next [`Signouts::sign_out`] of the user, or at
    /// shutdown.
    pub fn token(&self, user_id: i64) -> CancellationToken {
        let mut users = self.users.lock().expect("no panic holds the lock");
        users
            .entry(user_id)
            .or_insert_with(|| self.stopping.child_token())
            .clone()
    }

    /// Whether the server is stopping: from then on every token is cancelled.
    pub(crate) fn stopping(&self) -> bool {
        self.stopping.is_cancelled()
    }

    /// Wakes the open event streams of `user_id`: those of the sessions that ended stop, the others go on
    /// with the current rights of the user.
    pub fn sign_out(&self, user_id: i64) {
        let token = self
            .users
            .lock()
            .expect("no panic holds the lock")
            .remove(&user_id);
        if let Some(token) = token {
            token.cancel();
        }
    }
}

#[cfg(test)]
mod tests;

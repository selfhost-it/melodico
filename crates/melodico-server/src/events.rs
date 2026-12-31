//! `GET /api/events`: the events a user may see, as Server-Sent Events.

use std::convert::Infallible;
use std::time::Duration;

use axum::Extension;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::header::HeaderName;
use axum::response::IntoResponse;
use axum::response::sse::{self, KeepAlive, Sse};
use futures_util::{Stream, StreamExt, stream};
use melodico_core::access::Access;
use melodico_core::db::Db;
use melodico_core::events::{Audience, Event};
use melodico_core::metrics::{SseEnd, metrics};
use melodico_core::sessions;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::Signouts;
use crate::auth::{CurrentUser, unauthorized};
use crate::error::ApiError;
use crate::session::{Session, now};

/// A comment line this often keeps proxies from closing a quiet stream.
pub const HEARTBEAT: Duration = Duration::from_secs(25);

/// Tells nginx not to buffer the stream, so each event reaches the client at once (Caddy does
/// not buffer event streams).
const NO_BUFFERING: (HeaderName, HeaderValue) = (
    HeaderName::from_static("x-accel-buffering"),
    HeaderValue::from_static("no"),
);

/// The stream of the events `viewer` may see. It ends when the server stops, when its session ends,
/// or when the client falls behind; the client reloads its data when it connects again.
#[utoipa::path(
    get,
    path = "/api/events",
    operation_id = "events_stream",
    tag = "server",
    responses((status = 200, description = "The events of the user (docs/architecture.md)", body = String, content_type = "text/event-stream"))
)]
pub(crate) async fn stream(
    method: axum::http::Method,
    viewer: CurrentUser,
    Extension(session): Extension<Session>,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, ApiError> {
    let token = sign_out_token(&state.db, &state.signouts, &session).await?;
    if method == axum::http::Method::HEAD {
        let empty = stream::empty::<Result<sse::Event, Infallible>>();
        return Ok(([NO_BUFFERING], Sse::new(empty)).into_response());
    }
    let watch = Watch {
        db: state.db.clone(),
        signouts: state.signouts.clone(),
        session,
        token,
    };
    let events = visible(state.events.subscribe(), viewer, watch);
    let events = events.map(|event| {
        Ok::<_, Infallible>(sse::Event::default().event(event.name).data(&*event.data))
    });
    // Firefox opens the stream on its first bytes, not on the headers: a comment at once tells the
    // app the server answers, before the first event or heartbeat.
    let hello = stream::once(async { Ok(sse::Event::default().comment("ready")) });
    let stream = Sse::new(hello.chain(events)).keep_alive(KeepAlive::new().interval(HEARTBEAT));
    Ok(([NO_BUFFERING], stream).into_response())
}

/// The token that the next sign-out of the user of `session` cancels. The middleware checked the
/// session before this handler ran; a sign-out in between has already cancelled the old token of the
/// user, so the session is checked again once the token is taken: 401 if it has ended. The sign-outs
/// revoke in the database before they cancel the token.
pub(crate) async fn sign_out_token(
    db: &Db,
    signouts: &Signouts,
    session: &Session,
) -> Result<CancellationToken, ApiError> {
    Ok(renew(db, signouts, session).await?.0)
}

/// The token of the user of `session` and what the user may do now, once the session is checked.
async fn renew(
    db: &Db,
    signouts: &Signouts,
    session: &Session,
) -> Result<(CancellationToken, Access), ApiError> {
    let token = signouts.token(session.user_id);
    match sessions::active(db, &session.id, now()).await {
        Ok(Some(active)) => Ok((token, active.access)),
        Ok(None) => Err(unauthorized()),
        Err(e) => Err(ApiError::internal(e)),
    }
}

/// The session a stream serves, and the token that the next sign-out of its user cancels.
pub(crate) struct Watch {
    pub db: Db,
    pub signouts: Signouts,
    pub session: Session,
    pub token: CancellationToken,
}

impl Watch {
    /// After a sign-out of the user: what the user may do now if this session goes on, with a new
    /// token or the cause of the disconnection. So signing out one window, or changing the
    /// rights of the user, does not cut the streams of the others. A second sign-out during the check cancels
    /// the new token too: it is kept, so [`visible`] wakes at once and checks the session again.
    async fn renew(&mut self) -> Result<Access, SseEnd> {
        if self.signouts.stopping() {
            return Err(SseEnd::Shutdown);
        }
        let renewed = renew(&self.db, &self.signouts, &self.session).await;
        if self.signouts.stopping() {
            return Err(SseEnd::Shutdown);
        }
        let (token, access) = renewed.map_err(|error| {
            if error.status == axum::http::StatusCode::UNAUTHORIZED {
                SseEnd::SessionEnded
            } else {
                SseEnd::Error
            }
        })?;
        self.token = token;
        Ok(access)
    }
}

/// The events of `receiver` that `viewer` may see, while the session of `watch` lasts. A client
/// that falls more than [`CAPACITY`](melodico_core::events::CAPACITY) events behind has lost some:
/// its stream ends, and the client connects again and reloads its data. The other clients never wait.
fn visible(
    receiver: Receiver<Event>,
    viewer: CurrentUser,
    watch: Watch,
) -> impl Stream<Item = Event> {
    stream::unfold(
        (receiver, watch, viewer, metrics().subscribe()),
        move |(mut receiver, mut watch, mut viewer, subscription)| async move {
            loop {
                // The sign-out first: an event sent after a change of rights goes by the new rights.
                let outcome = tokio::select! {
                    biased;
                    () = watch.token.cancelled() => {
                        let access = match watch.renew().await {
                            Ok(access) => access,
                            Err(reason) => {
                                subscription.finish(reason);
                                return None;
                            }
                        };
                        if access == viewer.access {
                            continue;
                        }
                        viewer.access = access;
                        // The window reloads what it shows: the sidebar and pages follow the rights.
                        let changed = Event {
                            name: "rights.changed",
                            data: "{}".into(),
                            audience: Audience::User(viewer.user_id),
                        };
                        return Some((changed, (receiver, watch, viewer, subscription)));
                    }
                    outcome = receiver.recv() => outcome,
                };
                match outcome {
                    Ok(event) if event.audience.admits(viewer.user_id, viewer.is_admin()) => {
                        return Some((event, (receiver, watch, viewer, subscription)));
                    }
                    Ok(_) => {}
                    Err(RecvError::Lagged(missed)) => {
                        subscription.finish(SseEnd::Lagged(missed));
                        tracing::debug!(missed, "a slow client lost events");
                        return None;
                    }
                    Err(RecvError::Closed) => {
                        subscription.finish(SseEnd::Unknown);
                        return None;
                    }
                }
            }
        },
    )
}

#[cfg(test)]
mod tests;

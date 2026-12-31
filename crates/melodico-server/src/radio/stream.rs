//! `GET /api/radio/stations/{id}/stream`: a station played through the server.

use std::io;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{StreamExt, stream};
use melodico_core::events::Audience;
use melodico_core::metrics::delivery::{Api, Playback};
use melodico_core::metrics::radio::{Decision, Opening, Relay};
use melodico_media::radio::{Error, MAX_STREAMS};
use serde_json::json;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The audio of the station `id`, without ICY metadata, in the type the station gives. The title
/// on air goes to the listener as the event `radio.title`. The stream ends when the listener
/// leaves, the station stops or the server shuts down.
#[utoipa::path(
    get,
    path = "/api/radio/stations/{id}/stream",
    operation_id = "radio_stream_play",
    tag = "radio",
    params(("id" = String, Path)),
    responses((status = 200, description = "The audio of the station, in its own format", content_type = "audio/mpeg"))
)]
pub(crate) async fn play(
    listener: CurrentUser,
    method: Method,
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let mut observation = Opening::new(Api::Rest, method != Method::HEAD);
    // It notes a listen and takes a stream: not for a page of another site, a sibling host too.
    if crate::security::from_another_site(&headers) {
        observation.result = Decision::Denied;
        return Err(crate::security::cross_origin());
    }
    open(&state, listener.user_id, id, observation, method).await
}

/// The stream of the station `id` for `user`, as [`play`] answers it: also behind the signed
/// addresses of the apps (`crate::subsonic`).
pub(crate) async fn open(
    state: &AppState,
    user: i64,
    id: String,
    mut observation: Opening,
    method: Method,
) -> Result<Response, ApiError> {
    let source = melodico_core::radio::source(&state.db, user, &id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| {
            observation.result = Decision::InvalidSource;
            ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such station")
        })?;
    let max = melodico_core::radio::max_streams(&state.db, MAX_STREAMS).await;
    let (events, station) = (state.events.clone(), id.clone());
    let on_title = move |title: String| {
        let data = json!({ "station_id": station, "title": title });
        events.publish("radio.title", Audience::User(user), &data);
    };
    // Public addresses only, but for a personal station of an admin.
    let mut live = match state
        .streams
        .open_observed(
            &source.url,
            source.local,
            max,
            on_title,
            &mut observation.result,
        )
        .await
    {
        Ok(live) => live,
        Err(Error::Busy) => {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "too_many_streams",
                "too many radio streams are playing",
            ));
        }
        Err(e @ (Error::Failed(_) | Error::Hls)) => {
            tracing::warn!(station = %id, error = %e, "cannot play a station");
            return Err(ApiError::new(
                StatusCode::BAD_GATEWAY,
                "station_unavailable",
                "the station cannot be played now",
            ));
        }
    };
    let api = observation.api;
    drop(observation);
    if method != Method::HEAD {
        live.observe(Relay::new(state.stopping.clone()));
    }
    if let Err(e) = melodico_core::radio::history::add(&state.db, user, &id).await {
        tracing::warn!(error = %e, "cannot note a radio listen");
    }
    // radio-browser ranks its own stations only: a personal one stays on the server.
    if !source.custom {
        state.clicks.count(user, &id);
    }
    let content_type = live.content_type().to_owned();
    let audio = stream::unfold(live, |mut live| async move {
        let chunk = live.next().await?;
        Some((chunk.map_err(io::Error::other), live))
    })
    .take_until(state.stopping.clone().cancelled_owned());
    let headers = [
        (CONTENT_TYPE, content_type),
        (CACHE_CONTROL, "no-store".to_owned()),
    ];
    let response = (headers, Body::from_stream(audio)).into_response();
    if method == Method::HEAD {
        return Ok(response);
    }
    Ok(crate::metrics::body::playback(
        response,
        Playback::Radio,
        api,
        &state.stopping,
    ))
}

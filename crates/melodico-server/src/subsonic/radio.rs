//! The radio of the apps: `getInternetRadioStations` gives the favorites of the user, then
//! the published personal stations, each with a `streamUrl` signed with the key of the app
//! (`melodico_core::app_keys::Signer`): `/rest/radio/{key}/{station}?sig=`, which an app opens as it
//! is, without signing in, and which plays the station through the server as the web app does.
//! Revoking the key stops its addresses. The stations are managed in the web app: creating, changing
//! or deleting one here is error 50. See docs/subsonic.md, "Internet radio".

use std::collections::HashSet;

use axum::extract::{Path, Query, State};
use axum::http::header::HOST;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use melodico_core::access::Library;
use melodico_core::app_keys;
use melodico_core::radio::{custom, favorites};
use serde::Deserialize;
use serde_json::{Value, json};

use super::response::{Code, Error, Reply, payload};
use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// Error 50 of `create`, `update` and `deleteInternetRadioStation`.
pub(super) fn managed_in_web_app() -> Error {
    Error::new(
        Code::NotAuthorized,
        "the radio stations are managed in the web app",
    )
}

/// `getInternetRadioStations`: the favorites of `me`, then the published personal stations, with
/// addresses signed with the key `key_id`. Error 50 without the Radio library.
pub(super) async fn stations(
    state: &AppState,
    me: &CurrentUser,
    key_id: i64,
    headers: &HeaderMap,
) -> Reply {
    if !me.access.libraries.contains(Library::Radio) {
        return Err(Error::new(
            Code::NotAuthorized,
            "this user has no radio library",
        ));
    }
    let signer = app_keys::signer(&state.db, &state.master_key, key_id)
        .await
        .map_err(Error::internal)?
        .map_err(|_| Error::new(Code::NotAuthorized, "the key of the app no longer works"))?;
    let favorites = favorites::list(&state.db, me.user_id)
        .await
        .map_err(Error::internal)?;
    let visible = custom::visible(&state.db, me.user_id)
        .await
        .map_err(Error::internal)?;
    let base = base(state, headers);
    let favorites = favorites.iter().map(|s| (&s.id, &s.name, &s.homepage));
    let published = visible.iter().filter(|s| s.published);
    let mut seen = HashSet::new();
    let station: Vec<Value> = favorites
        .chain(published.map(|s| (&s.id, &s.name, &s.homepage)))
        .filter(|(id, ..)| seen.insert(id.as_str()))
        .map(|(id, name, homepage)| {
            let sig = signer.sign(id);
            let mut item = json!({
                "id": id,
                "name": name,
                "streamUrl": format!("{base}/rest/radio/{key_id}/{id}?sig={sig}"),
            });
            if !homepage.is_empty() {
                item["homePageUrl"] = json!(homepage);
            }
            item
        })
        .collect();
    Ok(payload(json!({
        "internetRadioStations": { "internetRadioStation": station }
    })))
}

/// Where the apps reach melodico: `public_url`, else the `Host` of the request, over HTTP.
fn base(state: &AppState, headers: &HeaderMap) -> String {
    if let Some(url) = &state.site.public_url {
        return url.as_str().trim_end_matches('/').to_owned();
    }
    let host = headers.get(HOST).and_then(|host| host.to_str().ok());
    format!("http://{}", host.unwrap_or("localhost"))
}

#[derive(Deserialize)]
pub(super) struct Signature {
    sig: Option<String>,
}

/// `GET /rest/radio/{key}/{station}?sig=`: the station played through the server for the user of
/// the key `key`, if `sig` is the signature of `station` with it and the user still has the apps
/// and the Radio library. Else 403: an address without `sig`, of another station or of a revoked
/// key.
pub(super) async fn signed(
    method: axum::http::Method,
    State(state): State<AppState>,
    Path((key, station)): Path<(i64, String)>,
    Query(query): Query<Signature>,
) -> Result<Response, ApiError> {
    use melodico_core::metrics::{
        delivery::Api,
        radio::{Decision, Opening},
    };
    let mut observation = Opening::new(Api::Subsonic, method != axum::http::Method::HEAD);
    let signer = app_keys::signer(&state.db, &state.master_key, key)
        .await
        .map_err(ApiError::internal)?;
    let user = signer.ok().filter(|signer| {
        signer.access.libraries.contains(Library::Radio)
            && query
                .sig
                .as_deref()
                .is_some_and(|sig| signer.check(&station, sig))
    });
    let Some(user) = user else {
        observation.result = Decision::Denied;
        tracing::warn!(
            key,
            "radio address of an app refused: not signed by a working key"
        );
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "forbidden",
            "this address is not signed by a working key",
        ));
    };
    crate::radio::stream::open(&state, user.user_id, station, observation, method).await
}

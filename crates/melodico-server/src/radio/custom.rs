//! Personal stations: added from a URL or from an M3U or PLS file, tried before they are
//! kept, visible to their owner only until an admin publishes them.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::radio::custom::{self, CustomStation, Fields};
use melodico_media::radio::{Error, MAX_STREAMS, first_stream};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::{CurrentUser, RequireAdmin};
use crate::error::ApiError;

/// Where the stream of a station is: a URL, or the text of an M3U or PLS file, whose first stream
/// is taken.
#[derive(Deserialize, utoipa::ToSchema)]
#[schema(as = StationStream)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stream {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    playlist: Option<String>,
}

/// A station as its owner gives it.
#[derive(Deserialize, utoipa::ToSchema)]
#[schema(as = CustomStationFields)]
#[serde(deny_unknown_fields)]
pub(crate) struct Given {
    name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    playlist: Option<String>,
    #[serde(default)]
    homepage: String,
    #[serde(default)]
    logo: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Publish {
    published: bool,
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", message)
}

fn not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such station")
}

impl Stream {
    /// The URL of the stream: the one given, or the first of the playlist.
    fn url(self) -> Result<String, ApiError> {
        match (self.url, self.playlist) {
            (Some(url), None) => Ok(url),
            (None, Some(playlist)) => match first_stream(&playlist) {
                Ok(url) => Ok(url.into()),
                Err(Error::Hls) => Err(hls()),
                Err(e) => Err(invalid(format!("the playlist: {e}"))),
            },
            _ => Err(invalid("give either a url or a playlist")),
        }
    }
}

fn hls() -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "hls_not_supported",
        "HLS streams are not supported: give the address of an MP3, AAC or Ogg stream",
    )
}

/// Tries the stream at `url` as the radio would play it: public addresses only, unless `local`, for
/// an admin. Its audio type, or that it cannot be played, and why for an admin.
async fn probe(state: &AppState, url: &str, local: bool) -> Result<String, ApiError> {
    let max = melodico_core::radio::max_streams(&state.db, MAX_STREAMS).await;
    match state.streams.open(url, local, max, |_| {}).await {
        Ok(live) => Ok(live.content_type().to_owned()),
        Err(Error::Hls) => Err(hls()),
        Err(Error::Busy) => Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "too_many_streams",
            "too many radio streams are playing",
        )),
        Err(Error::Failed(e)) => {
            tracing::info!(error = %e, "a station tried cannot be played");
            // The reason only for an admin: it can tell the names and the ports of the local network.
            let message = if local {
                format!("the station cannot be played: {e}")
            } else {
                "the station cannot be played".to_owned()
            };
            Err(ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "station_unavailable",
                message,
            ))
        }
    }
}

/// The fields of `given`, checked, and its stream tried, for `user`: an admin's station may use the
/// local network. `known` is the URL the station has now: it is not tried again.
async fn checked(
    state: &AppState,
    user: CurrentUser,
    given: Given,
    known: Option<&str>,
) -> Result<Fields, ApiError> {
    let stream = Stream {
        url: given.url,
        playlist: given.playlist,
    };
    let fields = Fields {
        name: given.name,
        url: stream.url()?,
        homepage: given.homepage,
        logo: given.logo,
    }
    .checked()
    .map_err(invalid)?;
    if known != Some(fields.url.as_str()) {
        probe(state, &fields.url, user.is_admin()).await?;
    }
    Ok(fields)
}

/// A personal station as a user sees it: its URL and logo only for its owner.
#[derive(Serialize, utoipa::ToSchema)]
#[schema(as = PersonalStation)]
pub(crate) struct View {
    id: String,
    name: String,
    homepage: String,
    published: bool,
    /// The user owns the station.
    mine: bool,
    /// Unix seconds.
    created_at: i64,
    /// For its owner only.
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    /// For its owner only; empty for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    logo: Option<String>,
}

/// A stream that plays: its URL and its audio type.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct StreamTest {
    url: String,
    content_type: String,
}

/// A station for `user`.
fn view(station: &CustomStation, user: i64) -> View {
    let mine = station.owner_id == user;
    View {
        id: station.id.clone(),
        name: station.name.clone(),
        homepage: station.homepage.clone(),
        published: station.published,
        mine,
        created_at: station.created_at,
        url: mine.then(|| station.url.clone()),
        logo: mine.then(|| station.logo.clone()),
    }
}

/// `GET /api/radio/custom-stations`: the user's personal stations and the published ones.
#[utoipa::path(
    get,
    path = "/api/radio/custom-stations",
    operation_id = "radio_custom_list",
    tag = "radio",
    responses((status = 200, description = "OK", body = Vec<View>))
)]
pub(crate) async fn list(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<Vec<View>>, ApiError> {
    let stations = custom::visible(&state.db, user.user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(
        stations.iter().map(|s| view(s, user.user_id)).collect(),
    ))
}

/// `POST /api/radio/custom-stations`: a new private station, once its stream plays.
#[utoipa::path(
    post,
    path = "/api/radio/custom-stations",
    operation_id = "radio_custom_create",
    tag = "radio",
    request_body = Given,
    responses((status = 201, description = "Created", body = View))
)]
pub(crate) async fn create(
    user: CurrentUser,
    State(state): State<AppState>,
    Json(given): Json<Given>,
) -> Result<(StatusCode, Json<View>), ApiError> {
    let fields = checked(&state, user, given, None).await?;
    let station = custom::create(&state.db, user.user_id, &fields)
        .await
        .map_err(ApiError::internal)?;
    Ok((StatusCode::CREATED, Json(view(&station, user.user_id))))
}

/// `PUT /api/radio/custom-stations/{id}`: changes a station of the user, which is private again until
/// the admin publishes it; a new URL is tried first.
#[utoipa::path(
    put,
    path = "/api/radio/custom-stations/{id}",
    operation_id = "radio_custom_update",
    tag = "radio",
    params(("id" = String, Path)),
    request_body = Given,
    responses((status = 200, description = "OK", body = View))
)]
pub(crate) async fn update(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(given): Json<Given>,
) -> Result<Json<View>, ApiError> {
    let db = &state.db;
    let own = custom::get(db, user.user_id, &id).await;
    let own = own.map_err(ApiError::internal)?;
    let own = own
        .filter(|s| s.owner_id == user.user_id)
        .ok_or_else(not_found)?;
    let fields = checked(&state, user, given, Some(&own.url)).await?;
    if !custom::update(db, user.user_id, &id, &fields)
        .await
        .map_err(ApiError::internal)?
    {
        return Err(not_found());
    }
    let station = custom::get(db, user.user_id, &id).await;
    let station = station.map_err(ApiError::internal)?.ok_or_else(not_found)?;
    Ok(Json(view(&station, user.user_id)))
}

/// `DELETE /api/radio/custom-stations/{id}`: deletes a station of the user, with its favorites and
/// history.
#[utoipa::path(
    delete,
    path = "/api/radio/custom-stations/{id}",
    operation_id = "radio_custom_delete",
    tag = "radio",
    params(("id" = String, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn delete(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let deleted = custom::delete(&state.db, user.user_id, &id).await;
    if !deleted.map_err(ApiError::internal)? {
        return Err(not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/radio/custom-stations/test`: tries a stream, as a new station would be: its audio
/// type, `hls_not_supported`, or `station_unavailable` with the reason. Public addresses only,
/// unless the user is an admin.
#[utoipa::path(
    post,
    path = "/api/radio/custom-stations/test",
    operation_id = "radio_custom_test",
    tag = "radio",
    request_body = Stream,
    responses((status = 200, description = "OK", body = StreamTest))
)]
pub(crate) async fn test(
    user: CurrentUser,
    State(state): State<AppState>,
    Json(stream): Json<Stream>,
) -> Result<Json<StreamTest>, ApiError> {
    let url = stream.url()?;
    let content_type = probe(&state, &url, user.is_admin()).await?;
    Ok(Json(StreamTest { url, content_type }))
}

/// `GET /api/admin/radio/custom-stations`: every personal station, for the admin to publish.
#[utoipa::path(
    get,
    path = "/api/admin/radio/custom-stations",
    operation_id = "radio_custom_all",
    tag = "radio",
    responses((status = 200, description = "OK", body = Vec<CustomStation>))
)]
pub(crate) async fn all(
    _: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Json<Vec<CustomStation>>, ApiError> {
    let stations = custom::all(&state.db).await;
    Ok(Json(stations.map_err(ApiError::internal)?))
}

/// `PUT /api/admin/radio/custom-stations/{id}`: `{"published": true}` shows the station to every
/// user, `false` to its owner only.
#[utoipa::path(
    put,
    path = "/api/admin/radio/custom-stations/{id}",
    operation_id = "radio_custom_publish",
    tag = "radio",
    params(("id" = String, Path)),
    request_body = Publish,
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn publish(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(publish): Json<Publish>,
) -> Result<StatusCode, ApiError> {
    let done = custom::publish(&state.db, &id, publish.published).await;
    if !done.map_err(ApiError::internal)? {
        return Err(not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

//! The Subsonic and `OpenSubsonic` API of the apps at `/rest`: `/rest/{method}` and
//! `/rest/{method}.view`, with GET or, with the extension `formPost`, POST of a form. Apps sign in
//! with their keys, never with a cookie, so `/rest` has no CSRF check. See docs/subsonic.md.

mod annotation;
mod auth;
mod books;
mod browse;
mod cover;
mod ids;
mod info;
mod items;
mod lists;
mod lyrics;
mod media;
mod playlists;
mod queue;
mod radio;
pub mod response;
mod scan;
mod search;
mod system;

use std::borrow::Cow;
use std::net::IpAddr;
use std::str::FromStr;

use axum::Router;
use axum::body::Body;
use axum::extract::{RawQuery, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use melodico_core::access::Library;
use melodico_core::metrics::{SubsonicResult, metrics};
use url::form_urlencoded;

use self::response::{Code, Error, Format, Payload, Reply, respond};
use crate::AppState;
use crate::auth::CurrentUser;
use crate::client::ClientIp;

/// The routes of the API of the apps.
pub(crate) fn router(state: &AppState) -> Router {
    let any = || get(rest).post(rest);
    Router::new()
        .route("/rest/{method}", any())
        .layer(crate::api_timeout())
        // The methods that send a track, without the API timeout: a stream ends when the app
        // leaves or the server stops.
        .route("/rest/stream", any())
        .route("/rest/stream.view", any())
        .route("/rest/download", any())
        .route("/rest/download.view", any())
        // The stream of a station from the signed address of `getInternetRadioStations`.
        .route(
            "/rest/radio/{key}/{station}",
            get(radio::signed).layer(axum::middleware::map_response(
                |response: Response| async move {
                    metrics().subsonic("stream", outcome(response.status()));
                    response
                },
            )),
        )
        .with_state(state.clone())
}

/// The longest name of an app (`c`) kept, in characters.
const CLIENT_LIMIT: usize = 100;

/// The parameters of a request: those of the query, then those of a form in the body.
pub struct Params(Vec<(String, String)>);

impl Params {
    /// The parameters of `query` and of `form`, the body of a POST of a form.
    pub fn parse(query: Option<&str>, form: Option<&[u8]>) -> Params {
        let query = form_urlencoded::parse(query.unwrap_or_default().as_bytes());
        let form = form_urlencoded::parse(form.unwrap_or_default());
        // The name of the app is kept short wherever it goes: the playing now, the plays, the queue.
        let owned = |(key, value): (Cow<'_, str>, Cow<'_, str>)| {
            let value = if key == "c" {
                value.chars().take(CLIENT_LIMIT).collect()
            } else {
                value.into_owned()
            };
            (key.into_owned(), value)
        };
        Params(query.chain(form).map(owned).collect())
    }

    /// The first value of `name`, if any.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Every value of `name`, in order: a parameter an app may repeat.
    pub fn all(&self, name: &str) -> Vec<&str> {
        let values = self.0.iter().filter(|(key, _)| key == name);
        values.map(|(_, value)| value.as_str()).collect()
    }

    /// The first value of `name`, or error 10.
    pub fn require(&self, name: &str) -> Result<&str, Error> {
        self.get(name).ok_or_else(|| Error::missing(name))
    }

    /// The first value of `name` as a number, if any; error 0 if it is not one.
    pub fn number<T: FromStr>(&self, name: &str) -> Result<Option<T>, Error> {
        let parse = |value: &str| {
            value.parse().map_err(|_| {
                Error::new(Code::Generic, format!("the parameter {name} is not valid"))
            })
        };
        self.get(name).map(parse).transpose()
    }
}

async fn rest(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    verb: Method,
    uri: Uri,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let is_form = headers
        .get(CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .is_some_and(|kind| kind.starts_with("application/x-www-form-urlencoded"));
    // Only a form is read, and within the API timeout: the routes of the streams have none, and a
    // body sent slowly must not hold a connection before the app has signed in.
    let form = if is_form {
        let read = axum::body::to_bytes(body, crate::BODY_LIMIT);
        match tokio::time::timeout(crate::API_TIMEOUT, read).await {
            Ok(Ok(bytes)) => Some(bytes),
            Ok(Err(_)) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
            Err(_) => return StatusCode::REQUEST_TIMEOUT.into_response(),
        }
    } else {
        None
    };
    let params = Params::parse(query.as_deref(), form.as_deref());
    let format = Format::parse(params.get("f"));
    let method = uri.path().rsplit('/').next().unwrap_or_default();
    let method = method.strip_suffix(".view").unwrap_or(method);
    let head = verb == Method::HEAD;
    let answer = answer(&state, ip, method, &params, (&headers, head), format).await;
    let result = match &answer {
        Ok(Answer::Ready(response)) => outcome(response.status()),
        Ok(Answer::Payload(_)) => SubsonicResult::Ok,
        Err(error) if error.retry_after.is_some() => SubsonicResult::Busy,
        Err(error) => error.outcome,
    };
    metrics().subsonic(method, result);
    match answer {
        Ok(Answer::Ready(response)) => response,
        Ok(Answer::Payload(payload)) => respond(Ok(payload), format),
        Err(error) => respond(Err(error), format),
    }
}

fn outcome(status: StatusCode) -> SubsonicResult {
    match status {
        StatusCode::NOT_MODIFIED => SubsonicResult::Ok,
        StatusCode::UNAUTHORIZED => SubsonicResult::Auth,
        StatusCode::NOT_FOUND => SubsonicResult::Missing,
        StatusCode::FORBIDDEN => SubsonicResult::Forbidden,
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => SubsonicResult::Busy,
        s if s.is_success() => SubsonicResult::Ok,
        s if s.is_server_error() => SubsonicResult::Internal,
        s if s.is_client_error() => SubsonicResult::Invalid,
        _ => SubsonicResult::Other,
    }
}

/// What a method answers: a payload in the envelope, or a complete HTTP response.
enum Answer {
    Payload(Payload),
    Ready(Response),
}

/// The answer to `method`, for the app that `params` sign in from `ip`; `headers` are those of
/// the request, as `Range` for a file, and `head` tells a `HEAD` request.
async fn answer(
    state: &AppState,
    ip: IpAddr,
    method: &str,
    params: &Params,
    (headers, head): (&HeaderMap, bool),
    format: Format,
) -> Result<Answer, Error> {
    // OpenSubsonic wants it public: an app reads it before it knows how to sign in.
    if method == "getOpenSubsonicExtensions" {
        return Ok(Answer::Payload(system::extensions()));
    }
    check_client(params)?;
    let key = auth::sign_in(state, params, ip).await?;
    let me = CurrentUser {
        user_id: key.user_id,
        access: key.access,
    };
    if books::selected(method, params)? {
        return books::answer(state, &me, method, params, (headers, head)).await;
    }
    if let Some(file) = media::answer(state, &me, method, params, (headers, head)).await {
        return file.map(Answer::Ready);
    }
    if matches!(method, "search2" | "search3") {
        let user = listener(&me)?;
        return search::search(state, user, params, method == "search3", format)
            .await
            .map(Answer::Ready);
    }
    data(state, &me, key.key_id, method, params, headers)
        .await
        .map(Answer::Payload)
}

/// The answer to `method` of `me`, signed in with the key `key`, a method whose answer is a
/// payload.
async fn data(
    state: &AppState,
    me: &CurrentUser,
    key: i64,
    method: &str,
    params: &Params,
    headers: &HeaderMap,
) -> Reply {
    match method {
        "ping" => Ok(system::ping()),
        "getLicense" => Ok(system::license()),
        "getUser" => system::user(state, me, params).await,
        "getMusicFolders" => Ok(system::music_folders(me)),
        "scrobble" => annotation::scrobble(state, me, key, params).await,
        "getScanStatus" => scan::status(state).await,
        "startScan" => scan::start(state, me).await,
        "getInternetRadioStations" => radio::stations(state, me, key, headers).await,
        "createInternetRadioStation"
        | "updateInternetRadioStation"
        | "deleteInternetRadioStation" => Err(radio::managed_in_web_app()),
        _ => library(state, me, method, params, headers).await,
    }
}

/// The answer to `method`, a method of the music library, for `me`.
async fn library(
    state: &AppState,
    me: &CurrentUser,
    method: &str,
    params: &Params,
    headers: &HeaderMap,
) -> Reply {
    // The music library is needed: checked once the method is known.
    let user = || listener(me);
    match method {
        "getIndexes" => browse::indexes(state, user()?, params, false).await,
        "getArtists" => browse::indexes(state, user()?, params, true).await,
        "getArtist" => browse::artist(state, user()?, params).await,
        "getMusicDirectory" => browse::directory(state, user()?, params).await,
        "getGenres" => {
            user()?;
            browse::genres(state).await
        }
        "getAlbum" => lists::album(state, user()?, params).await,
        "getLyricsBySongId" => {
            user()?;
            lyrics::by_song(state, params).await
        }
        "getSong" => lists::song(state, user()?, params).await,
        "getAlbumList" => lists::album_list(state, user()?, params, false).await,
        "getAlbumList2" => lists::album_list(state, user()?, params, true).await,
        "getRandomSongs" => lists::random_songs(state, user()?, params).await,
        "getSongsByGenre" => lists::songs_by_genre(state, user()?, params).await,
        "getStarred" => lists::starred(state, user()?, false).await,
        "getStarred2" => lists::starred(state, user()?, true).await,
        "getTopSongs" => lists::top_songs(state, user()?, params).await,
        "getSimilarSongs" => lists::similar_songs(state, user()?, params, false).await,
        "getSimilarSongs2" => lists::similar_songs(state, user()?, params, true).await,
        "getArtistInfo" => info::artist(state, user()?, params, headers, false).await,
        "getArtistInfo2" => info::artist(state, user()?, params, headers, true).await,
        "getAlbumInfo" | "getAlbumInfo2" => info::album(state, user()?, params, headers).await,
        "getPlaylists" => playlists::list(state, user()?).await,
        "getPlaylist" => playlists::show(state, user()?, params).await,
        "createPlaylist" => playlists::create(state, me, params).await,
        "updatePlaylist" => playlists::update(state, me, params).await,
        "deletePlaylist" => playlists::delete(state, me, params).await,
        "star" => annotation::star(state, me, params, true).await,
        "unstar" => annotation::star(state, me, params, false).await,
        "setRating" => annotation::rate(state, me, params).await,
        "getNowPlaying" => annotation::now_playing(state, me, user()?).await,
        "getPlayQueue" => queue::get(state, user()?, false).await,
        "getPlayQueueByIndex" => queue::get(state, user()?, true).await,
        "savePlayQueue" => queue::save(state, user()?, params, params.require("c")?, false).await,
        "savePlayQueueByIndex" => {
            queue::save(state, user()?, params, params.require("c")?, true).await
        }
        _ => Err(Error::new(
            Code::Generic,
            format!("unknown method {method}"),
        )),
    }
}

/// The id of `me`, who needs the music library: else error 50.
fn listener(me: &CurrentUser) -> Result<i64, Error> {
    if me.access.libraries.contains(Library::Music) {
        Ok(me.user_id)
    } else {
        Err(Error::new(
            Code::NotAuthorized,
            "this user has no music library",
        ))
    }
}

/// The id of `me`, who may change what they do with the music library: a contributor of it,
/// else error 50.
fn contributor(me: &CurrentUser, what: &str) -> Result<i64, Error> {
    let user = listener(me)?;
    if !me.access.role.contributes() {
        return Err(Error::new(
            Code::NotAuthorized,
            format!("a listener does not {what}"),
        ));
    }
    Ok(user)
}

/// Checks the parameters every request needs: `c`, the app, and `v`, the version of the API it
/// speaks. A version of another major, or newer than [`response::VERSION`], is refused.
fn check_client(params: &Params) -> Result<(), Error> {
    params.require("c")?;
    let version = params.require("v")?;
    let mut numbers = version.split('.').map(str::parse::<u32>);
    let (Some(Ok(major)), Some(Ok(minor))) = (numbers.next(), numbers.next()) else {
        return Err(Error::new(
            Code::Generic,
            format!("the version {version} is not valid"),
        ));
    };
    match (major, minor) {
        (0, _) => Err(Error::new(
            Code::ClientMustUpgrade,
            "incompatible Subsonic REST protocol version: the client must upgrade",
        )),
        (1, ..=16) => Ok(()),
        _ => Err(Error::new(
            Code::ServerMustUpgrade,
            "incompatible Subsonic REST protocol version: the server must upgrade",
        )),
    }
}

//! The methods that send a file: `stream`, a track as the quality policy decides from
//! `maxBitRate`, `format` and `timeOffset`, and `download`, the original file of a track or the
//! ZIP of an album. HLS is not supported. They share the code of the web player and of the
//! downloads (`crate::library`). See docs/subsonic.md, "Streams and downloads". The images
//! (`getCoverArt`) are in `super::cover`.

use std::str::FromStr;

use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use melodico_core::access::{Library, Permission};
use melodico_media::policy::{Format, Request};

use super::Params;
use super::cover;
use super::ids::Id;
use super::response::{Code, Error};
use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::library::download;
use crate::library::stream::{self, Play};

/// The answer of `method` when it sends a file: the file, or an error in the envelope. `None` for
/// the other methods.
pub(super) async fn answer(
    state: &AppState,
    me: &CurrentUser,
    method: &str,
    params: &Params,
    (headers, head): (&HeaderMap, bool),
) -> Option<Result<Response, Error>> {
    let answer = match method {
        "stream" => play(state, me, params, (headers, head)).await,
        "download" => save(state, me, params, headers, head).await,
        "getCoverArt" => cover::cover_art(state, me, params, headers).await,
        "hls.m3u8" => Err(Error::new(
            Code::Generic,
            "HLS is not supported: play the track with stream",
        )),
        "getAvatar" => Err(Error::new(Code::Generic, "avatars are not supported")),
        _ => return None,
    };
    Some(answer)
}

/// `stream`: the track `id` within the user's maximum quality.
async fn play(
    state: &AppState,
    me: &CurrentUser,
    params: &Params,
    (headers, head): (&HeaderMap, bool),
) -> Result<Response, Error> {
    music(me)?;
    let Id::Song(id) = Id::parse(params.require("id")?)? else {
        return Err(not_found());
    };
    stream::play(state, me, id, asked(params, head)?, headers)
        .await
        .map_err(subsonic)
}

/// What `params` ask of a stream, and whether only for its headers (`head`).
pub(super) fn asked(params: &Params, head: bool) -> Result<Play, Error> {
    Ok(Play {
        api: melodico_core::metrics::delivery::Api::Subsonic,
        request: Request {
            max_bitrate: number(params, "maxBitRate")?,
            format: params.get("format").and_then(format),
            ..Request::default()
        },
        unplayable: Vec::new(),
        offset: number(params, "timeOffset")?,
        estimate: params.get("estimateContentLength") == Some("true"),
        head,
    })
}

/// `download`: the original file of the track `id`, or the ZIP of the album `al-…`.
async fn save(
    state: &AppState,
    me: &CurrentUser,
    params: &Params,
    headers: &HeaderMap,
    head: bool,
) -> Result<Response, Error> {
    music(me)?;
    if !me
        .access
        .permissions
        .contains(Permission::DownloadOriginals)
    {
        return Err(Error::new(
            Code::NotAuthorized,
            "this user may not download the original files",
        ));
    }
    let saved = match Id::parse(params.require("id")?)? {
        Id::Song(id) => download::track_file(state, id, headers, head).await,
        Id::Album(id) => download::album_zip(state, id, head).await,
        Id::Artist(_) | Id::Playlist(_) => return Err(not_found()),
    };
    saved.map_err(subsonic)
}

/// Error 50 unless `me` has the music library.
pub(super) fn music(me: &CurrentUser) -> Result<(), Error> {
    if me.access.libraries.contains(Library::Music) {
        Ok(())
    } else {
        Err(Error::new(
            Code::NotAuthorized,
            "this user has no music library",
        ))
    }
}

pub(super) fn not_found() -> Error {
    Error::new(Code::NotFound, "not found")
}

/// The number `name`, if given; error 0 when it is not a number.
pub(super) fn number<T: FromStr>(params: &Params, name: &str) -> Result<Option<T>, Error> {
    params
        .get(name)
        .map(|value| {
            value
                .parse()
                .map_err(|_| Error::new(Code::Generic, format!("{name} must be a number")))
        })
        .transpose()
}

/// The format of `format`: `raw`, `mp3` or `opus`; any other leaves the choice to the server.
fn format(format: &str) -> Option<Format> {
    match format {
        "raw" => Some(Format::Raw),
        "mp3" => Some(Format::Mp3),
        "opus" => Some(Format::Opus),
        _ => None,
    }
}

/// An error of the web API as an error of the apps: a 404 is 70, a 403 is 50, any other 0.
pub(super) fn subsonic(error: ApiError) -> Error {
    let code = match error.status {
        StatusCode::NOT_FOUND => Code::NotFound,
        StatusCode::FORBIDDEN => Code::NotAuthorized,
        _ => Code::Generic,
    };
    Error {
        outcome: if error.code == "transcode_unavailable" {
            super::SubsonicResult::Internal
        } else {
            super::outcome(error.status)
        },
        ..Error::new(code, error.message)
    }
}

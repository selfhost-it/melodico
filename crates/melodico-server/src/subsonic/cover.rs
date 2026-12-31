//! `getCoverArt`: the cover of an album, also by the id of one of its tracks, the
//! picture of an artist, or the cover of a playlist, as a JPEG of the image service, cached on disk and with its `ETag`.
//! `getAvatar` is not supported. See docs/subsonic.md, "Covers".

use std::io;

use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use melodico_core::metrics::caches::Cache;
use melodico_core::playlists::{self, CoverFile};
use melodico_media::images::{Error as ImageError, Format, SIZES};
use melodico_scanner::covers::{self, Saved};

use super::Params;
use super::ids::Id;
use super::media::{music, number};
use super::response::{Code, Error};
use crate::AppState;
use crate::auth::CurrentUser;
use crate::images::{artist_picture, cover_path, fresh, loader};

/// The URL holds the credentials of the app: no shared cache keeps it, and the app asks again
/// with the `ETag`, since a new scan can change the cover.
const CACHE: &str = "private, no-cache";

/// An image to serve: the hash of its source, the key of the image service, and what reads it.
struct Source {
    hash: String,
    load: Box<dyn FnOnce() -> io::Result<Vec<u8>> + Send>,
}

/// `getCoverArt`: the image of `id` whose longest side is `size` at most (see [`size`]).
pub(super) async fn cover_art(
    state: &AppState,
    me: &CurrentUser,
    params: &Params,
    headers: &HeaderMap,
) -> Result<Response, Error> {
    music(me)?;
    let id = params.require("id")?;
    let size = requested_size(params)?;
    let id = Id::parse(id)?;
    let kind = if matches!(id, Id::Artist(_)) {
        Cache::Portrait
    } else {
        Cache::Cover
    };
    let source = match id {
        Id::Album(album) => {
            let saved = covers::album(&state.db, album).await;
            cover(state, saved.map_err(Error::internal)?)
        }
        Id::Song(track) => {
            let saved = covers::track(&state.db, track).await;
            cover(state, saved.map_err(Error::internal)?)
        }
        Id::Artist(artist) => picture(state, artist).await?,
        Id::Playlist(playlist) => playlist_cover(state, me.user_id, playlist).await?,
    };
    let Source { hash, load } = source.ok_or_else(no_image)?;
    respond(state, kind, size, headers, hash, load).await
}

pub(super) fn requested_size(params: &Params) -> Result<u32, Error> {
    Ok(size(number(params, "size")?))
}

pub(super) async fn respond(
    state: &AppState,
    kind: Cache,
    size: u32,
    headers: &HeaderMap,
    hash: String,
    load: impl FnOnce() -> io::Result<Vec<u8>> + Send + 'static,
) -> Result<Response, Error> {
    let etag = format!("\"{hash}-{size}\"");
    let validators = [(ETAG, etag.clone()), (CACHE_CONTROL, CACHE.to_owned())];
    if fresh(headers, &etag) {
        return Ok((StatusCode::NOT_MODIFIED, validators).into_response());
    }
    let image = match state
        .images
        .get_for(kind, &hash, size, Format::Jpeg, load)
        .await
    {
        Ok(image) => image,
        Err(ImageError::Internal(e)) => return Err(Error::internal(e)),
        Err(e) => {
            tracing::warn!(error = %e, "no image for a cover of the apps");
            return Err(no_image());
        }
    };
    let kind = [(CONTENT_TYPE, Format::Jpeg.content_type())];
    Ok((kind, validators, image).into_response())
}

/// The size of the image service for the longest side `asked`: the smallest that is at least as
/// large, else the largest. Without a size, or with 0, the largest.
fn size(asked: Option<u32>) -> u32 {
    let largest = SIZES[SIZES.len() - 1];
    match asked {
        None | Some(0) => largest,
        Some(asked) => SIZES
            .into_iter()
            .find(|size| *size >= asked)
            .unwrap_or(largest),
    }
}

/// The cover that the scan chose for an album, if any.
fn cover(state: &AppState, saved: Option<Saved>) -> Option<Source> {
    let Some(Saved {
        folder,
        source,
        reference: Some(reference),
        hash: Some(hash),
    }) = saved
    else {
        return None;
    };
    let load = Box::new(loader(state, folder, source, reference, hash.clone()));
    Some(Source { hash, load })
}

/// The picture of the artist `id`, if it has one (`artists.image_ref`, as the other methods
/// say): the one of the web app, [`artist_picture`].
async fn picture(state: &AppState, id: i64) -> Result<Option<Source>, Error> {
    let picture = artist_picture(state, id).await.map_err(Error::internal)?;
    Ok(picture.map(|(_, hash, load)| Source { hash, load }))
}

/// The cover of the playlist `id` that `user` sees, if it has one: its collage or the image
/// uploaded for it. Error 70 if the user does not see the playlist.
async fn playlist_cover(state: &AppState, user: i64, id: i64) -> Result<Option<Source>, Error> {
    let Some(CoverFile { reference, hash }) = playlists::cover(&state.db, user, id).await? else {
        return Ok(None);
    };
    let Some(path) = cover_path(&state.data_dir, &reference) else {
        return Ok(None);
    };
    let load = Box::new(move || std::fs::read(path));
    Ok(Some(Source { hash, load }))
}

fn no_image() -> Error {
    Error::new(Code::NotFound, "no image")
}

#[cfg(test)]
mod tests;

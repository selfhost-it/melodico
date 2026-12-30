//! What the apps show beside an artist or an album: `getArtistInfo`, `getArtistInfo2`,
//! `getAlbumInfo` and `getAlbumInfo2`. Biographies come from the local catalog,
//! the images are those of `getCoverArt`, and similar artists share the most genres.

use axum::http::HeaderMap;
use axum::http::header::HOST;
use melodico_core::catalog;
use serde_json::{Value, json};
use url::form_urlencoded;

use super::Params;
use super::ids::Id;
use super::items;
use super::response::{Code, Error, Reply, payload};
use crate::AppState;

/// The parameters that sign a request in, copied in the URLs of the images.
const CREDENTIALS: [&str; 7] = ["apiKey", "u", "t", "s", "p", "c", "v"];

/// Where the apps reach melodico: `public_url`, else the `Host` of the request over HTTP.
fn base(state: &AppState, headers: &HeaderMap) -> String {
    if let Some(url) = &state.site.public_url {
        return url.as_str().trim_end_matches('/').to_owned();
    }
    let host = headers.get(HOST).and_then(|host| host.to_str().ok());
    format!("http://{}", host.unwrap_or("localhost"))
}

/// The URLs of the image `id` of `getCoverArt`, in three sizes, signed in as this request.
fn image_urls(base: &str, params: &Params, id: Id) -> [(&'static str, String); 3] {
    let mut query = form_urlencoded::Serializer::new(String::new());
    for name in CREDENTIALS {
        if let Some(value) = params.get(name) {
            query.append_pair(name, value);
        }
    }
    query.append_pair("id", &id.to_string());
    let query = query.finish();
    let url = |size: u32| format!("{base}/rest/getCoverArt?{query}&size={size}");
    [
        ("smallImageUrl", url(300)),
        ("mediumImageUrl", url(600)),
        ("largeImageUrl", url(1200)),
    ]
}

fn not_found(id: Id) -> Error {
    Error::new(Code::NotFound, format!("{id} not found"))
}

/// `getArtistInfo`, or `getArtistInfo2` with `id3`: biography, the image of the artist if it
/// has one, and up to `count` (20) similar artists.
pub(super) async fn artist(
    state: &AppState,
    user: i64,
    params: &Params,
    headers: &HeaderMap,
    id3: bool,
) -> Reply {
    let id = Id::parse(params.require("id")?)?;
    let Id::Artist(artist) = id else {
        return Err(not_found(id));
    };
    let mut found = catalog::artists(&state.db, user, &[artist]).await?;
    let artist_found = found.pop().ok_or_else(|| not_found(id))?;
    let count = params.number("count")?.unwrap_or(20).clamp(0, 500);
    let ids = catalog::similar_artists(&state.db, artist, count).await?;
    let similar = catalog::artists(&state.db, user, &ids).await?;
    let similar: Vec<Value> = similar.iter().map(items::artist).collect();
    let (biography, _) = melodico_core::library::artists::profile(&state.db, artist).await?;
    let mut info = json!({ "biography": biography.unwrap_or_default(), "similarArtist": similar });
    if artist_found.image {
        for (key, url) in image_urls(&base(state, headers), params, id) {
            info[key] = url.into();
        }
    }
    let key = if id3 { "artistInfo2" } else { "artistInfo" };
    Ok(payload(json!({ key: info })))
}

/// `getAlbumInfo` and `getAlbumInfo2`: no notes, and the cover of the album if it has one.
pub(super) async fn album(
    state: &AppState,
    user: i64,
    params: &Params,
    headers: &HeaderMap,
) -> Reply {
    let id = Id::parse(params.require("id")?)?;
    let Id::Album(album) = id else {
        return Err(not_found(id));
    };
    let mut found = catalog::albums(&state.db, user, &[album]).await?;
    let album_found = found.pop().ok_or_else(|| not_found(id))?;
    let mut info = json!({ "notes": "" });
    if album_found.cover {
        for (key, url) in image_urls(&base(state, headers), params, id) {
            info[key] = url.into();
        }
    }
    Ok(payload(json!({ "albumInfo": info })))
}

//! `search2` and `search3`: the artists, albums and songs whose name holds `query`,
//! each kind with its own count and offset. The empty query, or `""` as some apps send it, gives
//! every item by id, so the apps copy the library page by page. See docs/subsonic.md.

use axum::response::Response;
use melodico_core::catalog;
use melodico_core::search::Kind;

use super::Params;
use super::items;
use super::response::{Error, Format, Search};
use crate::AppState;

/// The most items of a kind a page gives: enough for the apps that copy the library in few pages.
const MAX_COUNT: i64 = 10_000;

/// The query of `params`, without white space or quotes around it.
fn query(params: &Params) -> &str {
    let query = params.get("query").unwrap_or_default().trim();
    query.trim_matches('"').trim()
}

/// The ids of `kind` of the page of `params` named by `prefix` (`artist`, `album`, `song`).
async fn page(
    state: &AppState,
    params: &Params,
    kind: Kind,
    prefix: &str,
) -> Result<Vec<i64>, Error> {
    let count: i64 = params.number(&format!("{prefix}Count"))?.unwrap_or(20);
    let offset: i64 = params.number(&format!("{prefix}Offset"))?.unwrap_or(0);
    let (count, offset) = (count.clamp(0, MAX_COUNT), offset.max(0));
    if count == 0 {
        return Ok(Vec::new());
    }
    Ok(catalog::search(&state.db, kind, query(params), count, offset).await?)
}

/// `search2` (folders), or `search3` with `id3`.
pub(super) async fn search(
    state: &AppState,
    user: i64,
    params: &Params,
    id3: bool,
    format: Format,
) -> Result<Response, Error> {
    let db = &state.db;
    // A client copying just the songs requests zero artists and albums.
    // Avoid loading those models or their credits for an empty page.
    let artists = {
        let ids = page(state, params, Kind::Artist, "artist").await?;
        if ids.is_empty() {
            Vec::new()
        } else {
            catalog::artists(db, user, &ids).await?
        }
    };
    let albums = {
        let ids = page(state, params, Kind::Album, "album").await?;
        if ids.is_empty() {
            Vec::new()
        } else {
            catalog::albums(db, user, &ids).await?
        }
    };
    let ids = page(state, params, Kind::Track, "song").await?;

    // Both formats order the lists by name. Convert one model at a time and
    // release it as soon as its bytes are in the response.
    let mut body = Search::new(format, id3);
    body.list("album", albums.into_iter().map(|a| items::album(&a, id3)));
    body.list("artist", artists.into_iter().map(|a| items::artist(&a)));
    catalog::song_batches(db, user, &ids, |songs| {
        body.list("song", songs.into_iter().map(|s| items::song(&s)));
    })
    .await?;
    Ok(body.finish())
}

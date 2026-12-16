//! `search2` and `search3`: the artists, albums and songs whose name holds `query`,
//! each kind with its own count and offset. The empty query, or `""` as some apps send it, gives
//! every item by id, so the apps copy the library page by page. See docs/subsonic.md.

use melodico_core::catalog;
use melodico_core::search::Kind;
use serde_json::Value;

use super::Params;
use super::items;
use super::response::{Error, Reply, object};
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
pub(super) async fn search(state: &AppState, user: i64, params: &Params, id3: bool) -> Reply {
    let db = &state.db;
    let ids = page(state, params, Kind::Artist, "artist").await?;
    let artist: Vec<Value> = catalog::artists(db, user, &ids)
        .await?
        .iter()
        .map(items::artist)
        .collect();
    let ids = page(state, params, Kind::Album, "album").await?;
    let albums = catalog::albums(db, user, &ids).await?;
    let album: Vec<Value> = albums.iter().map(|a| items::album(a, id3)).collect();
    let ids = page(state, params, Kind::Track, "song").await?;
    let song: Vec<Value> = catalog::songs(db, user, &ids)
        .await?
        .iter()
        .map(items::song)
        .collect();
    let key = if id3 {
        "searchResult3"
    } else {
        "searchResult2"
    };
    let found = object([
        ("artist", artist.into()),
        ("album", album.into()),
        ("song", song.into()),
    ]);
    Ok(object([(key, found.into())]))
}

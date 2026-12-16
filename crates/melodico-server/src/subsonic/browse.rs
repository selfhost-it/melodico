//! Browsing the library: `getIndexes` and `getMusicDirectory` by folders, `getArtists`
//! and `getArtist` by tags (ID3), and `getGenres`. An album is a folder, so the
//! folders of the apps are the main artists, then their albums, then the songs. See docs/subsonic.md.

use melodico_core::catalog::{self, Artist};
use melodico_core::library::genres;
use melodico_core::search::fold;
use serde_json::{Value, json};

use super::Params;
use super::ids::Id;
use super::items;
use super::response::{Code, Error, Reply, object, payload};
use crate::AppState;

/// `getIndexes`, or `getArtists` with `id3`: the main artists of an album, by letter. With
/// `ifModifiedSince` (Unix milliseconds) and no change since, `getIndexes` leaves the letters out.
pub(super) async fn indexes(state: &AppState, user: i64, params: &Params, id3: bool) -> Reply {
    let articles = &state.site.ignored_articles;
    if id3 {
        let index = index(main_artists(state, user).await?, articles);
        let artists = object([
            ("ignoredArticles", articles.as_str().into()),
            ("index", index.into()),
        ]);
        return Ok(object([("artists", artists.into())]));
    }
    let modified = catalog::last_modified(&state.db).await?;
    let since: Option<i64> = params.number("ifModifiedSince")?;
    let index = match since {
        Some(since) if since >= modified => Vec::new(),
        _ => index(main_artists(state, user).await?, articles),
    };
    let indexes = object([
        ("lastModified", modified.into()),
        ("ignoredArticles", articles.as_str().into()),
        ("index", index.into()),
    ]);
    Ok(object([("indexes", indexes.into())]))
}

async fn main_artists(state: &AppState, user: i64) -> Result<Vec<Artist>, Error> {
    let ids = catalog::main_artist_ids(&state.db).await?;
    Ok(catalog::artists(&state.db, user, &ids).await?)
}

/// The name of `name` that the indexes sort: folded, without a leading article of `articles`.
pub(super) fn sort_name(name: &str, articles: &str) -> String {
    let folded = fold(name);
    let skipped = articles.split_whitespace().find_map(|article| {
        let rest = folded.strip_prefix(&fold(article))?.strip_prefix(' ')?;
        (!rest.is_empty()).then(|| rest.to_owned())
    });
    skipped.unwrap_or(folded)
}

/// The letter of a sort name in the indexes: upper case, `#` for a name that does not start
/// with a letter.
pub(super) fn letter(sort_name: &str) -> String {
    match sort_name.chars().next() {
        Some(c) if c.is_alphabetic() => c.to_uppercase().collect(),
        _ => "#".to_owned(),
    }
}

/// `artists` grouped by letter, `#` first, each sorted by name without its article.
fn index(artists: Vec<Artist>, articles: &str) -> Vec<Value> {
    let mut keyed: Vec<(String, String, Artist)> = artists
        .into_iter()
        .map(|artist| {
            let name = sort_name(&artist.name, articles);
            (letter(&name), name, artist)
        })
        .collect();
    keyed.sort_by(|a, b| (&a.0, &a.1, a.2.id).cmp(&(&b.0, &b.1, b.2.id)));
    let mut groups: Vec<(String, Vec<Value>)> = Vec::new();
    for (letter, _, artist) in keyed {
        match groups.last_mut() {
            Some((current, group)) if *current == letter => group.push(items::artist(&artist)),
            _ => groups.push((letter, vec![items::artist(&artist)])),
        }
    }
    let groups = groups.into_iter();
    groups
        .map(|(name, artist)| json!({ "name": name, "artist": artist }))
        .collect()
}

/// The artist `id` that the library shows; error 70 for another id.
async fn one_artist(state: &AppState, user: i64, id: Id) -> Result<(i64, Artist), Error> {
    let not_found = || Error::new(Code::NotFound, format!("artist {id} not found"));
    let Id::Artist(artist) = id else {
        return Err(not_found());
    };
    let found = catalog::artists(&state.db, user, &[artist]).await?;
    Ok((artist, found.into_iter().next().ok_or_else(not_found)?))
}

/// The albums of the artist `artist`, as albums of ID3 or as folders.
async fn artist_albums(
    state: &AppState,
    user: i64,
    artist: i64,
    id3: bool,
) -> Result<Vec<Value>, Error> {
    let ids = catalog::artist_album_ids(&state.db, artist).await?;
    let albums = catalog::albums(&state.db, user, &ids).await?;
    Ok(albums.iter().map(|a| items::album(a, id3)).collect())
}

/// `getArtist`: an artist and its albums. A guest has no album, but is found.
pub(super) async fn artist(state: &AppState, user: i64, params: &Params) -> Reply {
    let (id, artist) = one_artist(state, user, Id::parse(params.require("id")?)?).await?;
    let mut fields = items::artist(&artist);
    fields["album"] = artist_albums(state, user, id, true).await?.into();
    Ok(payload(json!({ "artist": fields })))
}

/// `getMusicDirectory`: the albums of an artist, or the songs of an album.
pub(super) async fn directory(state: &AppState, user: i64, params: &Params) -> Reply {
    let id = Id::parse(params.require("id")?)?;
    let directory = if let Id::Album(album) = id {
        let found = catalog::albums(&state.db, user, &[album]).await?;
        let album = found
            .into_iter()
            .next()
            .ok_or_else(|| Error::new(Code::NotFound, format!("album {id} not found")))?;
        let ids = catalog::album_song_ids(&state.db, album.id).await?;
        let songs = catalog::songs(&state.db, user, &ids).await?;
        let child: Vec<Value> = songs.iter().map(items::song).collect();
        json!({
            "id": id.to_string(),
            "parent": album.artist_id.map(|a| Id::Artist(a).to_string()),
            "name": album.title,
            "starred": album.starred,
            "userRating": album.rating,
            "playCount": album.plays,
            "played": album.played,
            "child": child,
        })
    } else {
        let (artist_id, artist) = one_artist(state, user, id).await?;
        json!({
            "id": id.to_string(),
            "name": artist.name,
            "starred": artist.starred,
            "userRating": artist.rating,
            "child": artist_albums(state, user, artist_id, false).await?,
        })
    };
    Ok(payload(json!({ "directory": items::compact(directory) })))
}

/// `getGenres`: the genres of the present tracks, with their songs and albums.
pub(super) async fn genres(state: &AppState) -> Reply {
    let list = genres::list(&state.db).await?;
    let genre: Vec<Value> = list
        .iter()
        .map(
            |g| json!({ "value": g.name, "songCount": g.track_count, "albumCount": g.album_count }),
        )
        .collect();
    Ok(payload(json!({ "genres": { "genre": genre } })))
}

#[cfg(test)]
mod tests;

//! The lists of the apps: `getAlbum`, `getSong`, `getAlbumList` and `getAlbumList2`,
//! `getRandomSongs`, `getSongsByGenre`, `getStarred` and `getStarred2`, `getTopSongs`,
//! `getSimilarSongs` and `getSimilarSongs2`. See docs/subsonic.md.

use melodico_core::catalog::{self, AlbumList, Seed};
use melodico_core::home::Clock;
use serde_json::{Value, json};

use super::Params;
use super::ids::Id;
use super::items;
use super::response::{Code, Error, Reply, object, payload};
use crate::AppState;
use crate::session::now;

/// The most items a list gives at once.
const MAX_SIZE: i64 = 500;

/// The number `name` of `params`, `default` without it, at most [`MAX_SIZE`] and not negative.
fn size(params: &Params, name: &str, default: i64) -> Result<i64, Error> {
    Ok(params.number(name)?.unwrap_or(default).clamp(0, MAX_SIZE))
}

/// The offset `offset` of `params`, 0 without it.
fn offset(params: &Params) -> Result<i64, Error> {
    Ok(params.number::<i64>("offset")?.unwrap_or(0).max(0))
}

fn not_found(id: Id) -> Error {
    Error::new(Code::NotFound, format!("{id} not found"))
}

/// The songs `ids` as `user` sees them.
async fn songs(state: &AppState, user: i64, ids: &[i64]) -> Result<Vec<Value>, Error> {
    let songs = catalog::songs(&state.db, user, ids).await?;
    Ok(songs.iter().map(items::song).collect())
}

/// The answer `key` with the songs `ids` as `user` sees them.
async fn song_list(state: &AppState, user: i64, key: &str, ids: &[i64]) -> Reply {
    let list = object([("song", songs(state, user, ids).await?.into())]);
    Ok(object([(key, list.into())]))
}

/// The albums `ids`, of ID3 with `id3`, as `user` sees them.
async fn albums(state: &AppState, user: i64, ids: &[i64], id3: bool) -> Result<Vec<Value>, Error> {
    let albums = catalog::albums(&state.db, user, ids).await?;
    Ok(albums.iter().map(|a| items::album(a, id3)).collect())
}

/// `getAlbum`: an album and its songs.
pub(super) async fn album(state: &AppState, user: i64, params: &Params) -> Reply {
    let id = Id::parse(params.require("id")?)?;
    let Id::Album(album) = id else {
        return Err(not_found(id));
    };
    let mut found = albums(state, user, &[album], true).await?;
    let mut album_fields = found.pop().ok_or_else(|| not_found(id))?;
    let ids = catalog::album_song_ids(&state.db, album).await?;
    album_fields["song"] = songs(state, user, &ids).await?.into();
    Ok(payload(json!({ "album": album_fields })))
}

/// `getSong`: a song.
pub(super) async fn song(state: &AppState, user: i64, params: &Params) -> Reply {
    let id = Id::parse(params.require("id")?)?;
    let Id::Song(song) = id else {
        return Err(not_found(id));
    };
    let found = songs(state, user, &[song]).await?;
    let song = found.into_iter().next().ok_or_else(|| not_found(id))?;
    Ok(payload(json!({ "song": song })))
}

/// The list `type` of `params`.
fn album_list_type(params: &Params) -> Result<AlbumList, Error> {
    Ok(match params.require("type")? {
        "random" => AlbumList::Random,
        "newest" => AlbumList::Newest,
        "highest" => AlbumList::Highest,
        "frequent" => AlbumList::Frequent,
        "recent" => AlbumList::Recent,
        "alphabeticalByName" => AlbumList::ByName,
        "alphabeticalByArtist" => AlbumList::ByArtist,
        "starred" => AlbumList::Starred,
        "byYear" => {
            let year = |name| params.number(name)?.ok_or_else(|| Error::missing(name));
            AlbumList::ByYear {
                from: year("fromYear")?,
                to: year("toYear")?,
            }
        }
        "byGenre" => AlbumList::ByGenre(params.require("genre")?.to_owned()),
        other => {
            return Err(Error::new(
                Code::Generic,
                format!("the list type {other} is not valid"),
            ));
        }
    })
}

/// `getAlbumList` (folders), or `getAlbumList2` with `id3`.
pub(super) async fn album_list(state: &AppState, user: i64, params: &Params, id3: bool) -> Reply {
    let list = album_list_type(params)?;
    let (size, offset) = (size(params, "size", 10)?, offset(params)?);
    let ids = catalog::album_list(&state.db, user, &list, size, offset).await?;
    let album = albums(state, user, &ids, id3).await?;
    let key = if id3 { "albumList2" } else { "albumList" };
    let list = object([("album", album.into())]);
    Ok(object([(key, list.into())]))
}

/// `getRandomSongs`: random songs, of a genre and of years when asked.
pub(super) async fn random_songs(state: &AppState, user: i64, params: &Params) -> Reply {
    let years = (params.number("fromYear")?, params.number("toYear")?);
    let size = size(params, "size", 10)?;
    let ids = catalog::random_songs(&state.db, user, size, params.get("genre"), years).await?;
    song_list(state, user, "randomSongs", &ids).await
}

/// `getSongsByGenre`: the songs of a genre, page by page.
pub(super) async fn songs_by_genre(state: &AppState, user: i64, params: &Params) -> Reply {
    let genre = params.require("genre")?;
    let (count, offset) = (size(params, "count", 10)?, offset(params)?);
    let ids = catalog::genre_songs(&state.db, genre, count, offset).await?;
    song_list(state, user, "songsByGenre", &ids).await
}

/// `getStarred` (folders), or `getStarred2` with `id3`: the favorites of the user.
pub(super) async fn starred(state: &AppState, user: i64, id3: bool) -> Reply {
    let db = &state.db;
    let ids = catalog::starred(db, user, "artist").await?;
    let artist: Vec<Value> = catalog::artists(db, user, &ids)
        .await?
        .iter()
        .map(items::artist)
        .collect();
    let ids = catalog::starred(db, user, "album").await?;
    let album = albums(state, user, &ids, id3).await?;
    let ids = catalog::starred(db, user, "track").await?;
    let song = songs(state, user, &ids).await?;
    let key = if id3 { "starred2" } else { "starred" };
    let list = object([
        ("artist", artist.into()),
        ("album", album.into()),
        ("song", song.into()),
    ]);
    Ok(object([(key, list.into())]))
}

/// `getTopSongs`: the songs of an artist, by name, that the user played most.
pub(super) async fn top_songs(state: &AppState, user: i64, params: &Params) -> Reply {
    let artist = params.require("artist")?;
    let count = size(params, "count", 50)?;
    let ids = catalog::top_songs(&state.db, user, artist, count).await?;
    song_list(state, user, "topSongs", &ids).await
}

/// `getSimilarSongs`, or `getSimilarSongs2` with `id3`: the artist radio of a song, an album or an
/// artist, drawn for the day in UTC: the apps send no time zone.
pub(super) async fn similar_songs(
    state: &AppState,
    user: i64,
    params: &Params,
    id3: bool,
) -> Reply {
    let id = Id::parse(params.require("id")?)?;
    let db = &state.db;
    let (seed, known) = match id {
        Id::Artist(a) => (
            Seed::Artist(a),
            !catalog::artists(db, user, &[a]).await?.is_empty(),
        ),
        Id::Album(a) => (
            Seed::Album(a),
            !catalog::albums(db, user, &[a]).await?.is_empty(),
        ),
        Id::Song(s) => (
            Seed::Song(s),
            !catalog::songs(db, user, &[s]).await?.is_empty(),
        ),
        Id::Playlist(_) => return Err(not_found(id)),
    };
    if !known {
        return Err(not_found(id));
    }
    let count = size(params, "count", 50)?;
    let clock = Clock::new("UTC", now())?;
    let ids = catalog::similar_songs(db, user, seed, &clock, count).await?;
    let key = if id3 { "similarSongs2" } else { "similarSongs" };
    song_list(state, user, key, &ids).await
}

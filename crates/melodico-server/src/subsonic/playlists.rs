//! The playlists of the apps: `getPlaylists`, `getPlaylist`, `createPlaylist`,
//! `updatePlaylist` and `deletePlaylist`. An app sees the playlists of its user and those shared
//! by others; a smart playlist, computed with the data of its owner, and one of another user are
//! read-only: changing them is error 50. See docs/subsonic.md, "Playlists".

use std::collections::HashMap;

use melodico_core::access::Permission;
use melodico_core::catalog::{self, Song};
use melodico_core::playlists::{self, Changed, Edit, Playlist, Summary};
use melodico_core::users;
use serde_json::{Value, json};

use super::ids::{Id, songs as song_ids};
use super::response::{Code, Error, Payload, Reply, object, payload};
use super::{Params, items};
use crate::AppState;
use crate::auth::CurrentUser;

/// The most tracks of a smart playlist the apps get at once: one without a limit can hold the
/// whole library.
const SMART_MAX: i64 = 5000;

impl From<playlists::Error> for Error {
    fn from(error: playlists::Error) -> Self {
        use playlists::Error as Playlists;
        match error {
            Playlists::NotFound => Error::new(Code::NotFound, "playlist not found"),
            Playlists::InUse => Error::new(Code::Generic, "cover in use"),
            Playlists::NotOwner => read_only("only the owner changes a playlist"),
            Playlists::Invalid(message) => Error::new(Code::Generic, message),
            Playlists::Rules(problems) => Error::new(Code::Generic, format!("{problems:?}")),
            Playlists::Internal(cause) => Error::internal(cause),
        }
    }
}

fn read_only(message: &str) -> Error {
    Error::new(Code::NotAuthorized, message)
}

/// The playlist named by the parameter `name`: error 10 without it, 70 if it is not a playlist.
fn playlist_id(params: &Params, name: &str) -> Result<i64, Error> {
    match Id::parse(params.require(name)?)? {
        Id::Playlist(id) => Ok(id),
        other => Err(Error::new(Code::NotFound, format!("{other} not found"))),
    }
}

/// The usernames of the owners of `list`.
async fn owners(state: &AppState, list: &[Summary]) -> Result<HashMap<i64, String>, Error> {
    let mut names = HashMap::new();
    for owner in list.iter().map(|p| p.owner_id) {
        if names.contains_key(&owner) {
            continue;
        }
        let user = users::by_id(&state.db, owner).await;
        if let Some(user) = user.map_err(Error::internal)? {
            names.insert(owner, user.username);
        }
    }
    Ok(names)
}

/// `getPlaylists`: the playlists of the user and those shared by others, the last changed first.
pub(super) async fn list(state: &AppState, user: i64) -> Reply {
    let list = playlists::list(&state.db, user).await?;
    let owners = owners(state, &list).await?;
    let playlist: Vec<Value> = list
        .iter()
        .map(|p| {
            let owner = owners.get(&p.owner_id).map_or("", String::as_str);
            // The whole playlist, as the web app counts it: `duration_ms` is that of every track.
            items::playlist(p, owner, p.track_count, p.duration_ms)
        })
        .collect();
    Ok(payload(json!({ "playlists": { "playlist": playlist } })))
}

/// The playlist `id` as `user` sees it, its songs that are available, in order (of a smart
/// playlist, the first [`SMART_MAX`] now), and the position of each in the playlist.
async fn entries(
    state: &AppState,
    user: i64,
    id: i64,
) -> Result<(Playlist, Vec<Song>, Vec<i64>), Error> {
    let page = playlists::page(&state.db, user, id, 0, SMART_MAX).await?;
    let ids: Vec<i64> = page.tracks.iter().map(|e| e.track_id).collect();
    let songs = catalog::songs(&state.db, user, &ids).await?;
    // `songs` keeps the order of `ids` and leaves out a missing track every time it comes.
    let mut found = songs.iter().peekable();
    let positions = page
        .tracks
        .iter()
        .filter(|e| found.next_if(|s| s.id == e.track_id).is_some())
        .map(|e| e.position)
        .collect();
    Ok((page, songs, positions))
}

/// The playlist `id` with its songs, as `user` sees it: a `PlaylistWithSongs`.
async fn with_songs(state: &AppState, user: i64, id: i64) -> Reply {
    let (page, songs, _) = entries(state, user, id).await?;
    let owners = owners(state, std::slice::from_ref(&page.summary)).await?;
    let owner = owners
        .get(&page.summary.owner_id)
        .map_or("", String::as_str);
    let count = i64::try_from(songs.len()).unwrap_or(i64::MAX);
    let duration = songs.iter().map(|s| s.duration_ms).sum();
    let mut playlist = items::playlist(&page.summary, owner, count, duration);
    playlist["entry"] = songs.iter().map(items::song).collect::<Vec<_>>().into();
    Ok(object([("playlist", playlist)]))
}

/// `getPlaylist`: a playlist and its songs; a smart playlist computed now.
pub(super) async fn show(state: &AppState, user: i64, params: &Params) -> Reply {
    with_songs(state, user, playlist_id(params, "id")?).await
}

/// The id of `me`, who may make playlists: a contributor of the music library, else error 50.
fn contributor(me: &CurrentUser) -> Result<i64, Error> {
    super::contributor(me, "make playlists")
}

/// Error 50 unless `user` owns the playlist `id` and it is manual; 70 if the user does not see it.
async fn writable(state: &AppState, user: i64, id: i64) -> Result<(), Error> {
    if playlists::is_smart(&state.db, user, id).await? {
        return Err(read_only("a smart playlist is read-only in the apps"));
    }
    Ok(())
}

/// A playlist of `me` changed: its collage is made again and the views of the web app hear of it.
fn changed(state: &AppState, me: &CurrentUser, change: Changed) {
    state.collages.schedule(change.id);
    crate::playlists::changed(state, me, change);
}

/// `createPlaylist`: a new playlist `name` with the songs `songId`, or, with `playlistId`,
/// the songs of a playlist of the user replaced. The playlist and its songs.
pub(super) async fn create(state: &AppState, me: &CurrentUser, params: &Params) -> Reply {
    let user = contributor(me)?;
    let songs = song_ids(params, "songId")?;
    let id = if params.get("playlistId").is_some() {
        let id = playlist_id(params, "playlistId")?;
        writable(state, user, id).await?;
        let change = playlists::replace(&state.db, user, id, &songs).await?;
        changed(state, me, change);
        id
    } else {
        let name = params.require("name")?;
        let id = playlists::create_with(&state.db, user, name, "", &songs).await?;
        let shared = false;
        changed(state, me, Changed { id, shared });
        id
    };
    with_songs(state, user, id).await
}

/// `updatePlaylist`: the name, the comment, `public` (sharing, with the permission
/// `share_playlists`), the songs at `songIndexToRemove` taken out and `songIdToAdd` added at
/// the end, all at once.
pub(super) async fn update(state: &AppState, me: &CurrentUser, params: &Params) -> Reply {
    let user = contributor(me)?;
    let id = playlist_id(params, "playlistId")?;
    writable(state, user, id).await?;
    let shared = match params.get("public") {
        None => None,
        Some("true") => Some(true),
        Some("false") => Some(false),
        Some(_) => return Err(Error::new(Code::Generic, "public is true or false")),
    };
    if shared.is_some() && !me.access.permissions.contains(Permission::SharePlaylists) {
        return Err(read_only(
            "sharing a playlist needs the permission share_playlists",
        ));
    }
    let add = song_ids(params, "songIdToAdd")?;
    let indexes: Vec<usize> = params
        .all("songIndexToRemove")
        .into_iter()
        .map(|i| {
            i.parse()
                .map_err(|_| Error::new(Code::Generic, "songIndexToRemove is not valid"))
        })
        .collect::<Result<_, _>>()?;
    let mut remove = Vec::new();
    if !indexes.is_empty() {
        // The apps count the songs they got: a missing track is not one of them.
        let (_, _, positions) = entries(state, user, id).await?;
        for index in indexes {
            let position = positions.get(index).copied();
            remove.push(
                position.ok_or_else(|| {
                    Error::new(Code::Generic, format!("no song at index {index}"))
                })?,
            );
        }
    }
    let edit = Edit {
        name: params.get("name").map(str::to_owned),
        description: params.get("comment").map(str::to_owned),
        shared,
        smart: None,
    };
    let change = playlists::update_with(&state.db, user, id, &edit, &remove, &add).await?;
    changed(state, me, change);
    Ok(Payload::new())
}

/// `deletePlaylist`: deletes a playlist of the user.
pub(super) async fn delete(state: &AppState, me: &CurrentUser, params: &Params) -> Reply {
    let user = contributor(me)?;
    let id = playlist_id(params, "id")?;
    writable(state, user, id).await?;
    let change = playlists::delete(&state.db, user, id).await?;
    changed(state, me, change);
    Ok(Payload::new())
}

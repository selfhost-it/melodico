//! The methods of the system and of the user: `ping`, `getLicense`,
//! `getOpenSubsonicExtensions`, `getUser` and `getMusicFolders`. See docs/subsonic.md.

use melodico_core::access::{Access, Library, Permission, Role};
use melodico_core::users;
use serde_json::{Value, json};

use super::Params;
use super::response::{Code, Error, Payload, Reply, payload};
use crate::AppState;
use crate::auth::CurrentUser;

/// The extensions of `OpenSubsonic` that melodico implements, each in version 1.
const EXTENSIONS: [&str; 5] = [
    "apiKeyAuthentication",
    "formPost",
    "indexBasedQueue",
    "songLyrics",
    "transcodeOffset",
];
/// Library identifiers shared by `getUser` and `getMusicFolders`.
const MUSIC_FOLDER: i64 = 1;
pub(super) const BOOKS_FOLDER: i64 = 2;

pub(super) fn ping() -> Payload {
    Payload::new()
}

/// melodico needs no license: it is always valid.
pub(super) fn license() -> Payload {
    payload(json!({ "license": { "valid": true } }))
}

/// The extensions, for anyone: `OpenSubsonic` wants the method public.
pub(super) fn extensions() -> Payload {
    let list: Vec<Value> = EXTENSIONS
        .iter()
        .map(|name| json!({ "name": name, "versions": [1] }))
        .collect();
    payload(json!({ "openSubsonicExtensions": list }))
}

/// The libraries enabled for `me`.
pub(super) fn music_folders(me: &CurrentUser) -> Payload {
    let folders: Vec<Value> = folders(me.access)
        .into_iter()
        .map(|id| json!({ "id": id, "name": if id == MUSIC_FOLDER {"Musica"} else {"Audiolibri"} }))
        .collect();
    payload(json!({ "musicFolders": { "musicFolder": folders } }))
}

/// The ids of the folders of a user with `access`.
fn folders(access: Access) -> Vec<i64> {
    let music = access.libraries.contains(Library::Music);
    let books = access.libraries.contains(Library::Audiobooks);
    music
        .then_some(MUSIC_FOLDER)
        .into_iter()
        .chain(books.then_some(BOOKS_FOLDER))
        .collect()
}

/// The user `username` with its roles: one's own, or anyone's for an admin (else error 50).
pub(super) async fn user(state: &AppState, me: &CurrentUser, params: &Params) -> Reply {
    let username = params.require("username")?;
    let not_found = || Error::new(Code::NotFound, format!("user {username} not found"));
    let id = if me.is_admin() {
        let found = users::credentials(&state.db, username)
            .await
            .map_err(Error::internal)?;
        found.ok_or_else(not_found)?.user_id
    } else {
        me.user_id
    };
    let user = users::by_id(&state.db, id)
        .await
        .map_err(Error::internal)?
        .ok_or_else(not_found)?;
    if !user.username.eq_ignore_ascii_case(username) {
        return Err(Error::new(
            Code::NotAuthorized,
            "only an admin can see other users",
        ));
    }
    let mut fields = roles(user.access);
    fields.insert("username".to_owned(), user.username.into());
    if let Some(email) = user.email {
        fields.insert("email".to_owned(), email.into());
    }
    Ok(payload(json!({ "user": fields })))
}

/// The roles of Subsonic of a user with `access`, and its folders. melodico has no podcasts, jukebox,
/// public shares, uploads or video.
fn roles(access: Access) -> Payload {
    let admin = access.role == Role::Admin;
    let contributes = access.role.contributes();
    payload(json!({
        "scrobblingEnabled": true,
        "adminRole": admin,
        "settingsRole": admin,
        "streamRole": true,
        "downloadRole": access.permissions.contains(Permission::DownloadOriginals),
        "playlistRole": contributes,
        "commentRole": contributes,
        "coverArtRole": admin && (access.libraries.music || access.libraries.audiobooks),
        "uploadRole": false,
        "podcastRole": false,
        "jukeboxRole": false,
        "shareRole": false,
        "videoConversionRole": false,
        "folder": folders(access),
    }))
}

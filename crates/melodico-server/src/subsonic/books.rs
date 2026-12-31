//! Audiobooks have a distinct id namespace so music endpoints cannot interpret a
//! file as a track with the same numeric id. Unscoped searches keep their music semantics.

mod browse;

use super::{
    Answer, Params, cover, items,
    media::{self, not_found},
    response::{Code, Error, Payload, Reply, payload},
    system::BOOKS_FOLDER,
};
use crate::{AppState, audiobooks::media as audio, auth::CurrentUser};
use axum::http::HeaderMap;
use melodico_core::metrics::{
    bookmarks::{Operation, Outcome},
    delivery::Api,
    metrics,
};
use melodico_core::{
    access::Library,
    audiobooks::subsonic::{self, Selection, Song},
    users,
};
use melodico_media::original::content_type;
use serde_json::{Value, json};

/// Requests scoped to folder 2 must never fall back to music, even for an
/// unsupported method. Conversely a file id cannot override an explicit music scope.
pub(super) fn selected(method: &str, params: &Params) -> Result<bool, Error> {
    let id = params.get("id").unwrap_or_default();
    let books = matches!(method, "getBookmarks" | "createBookmark" | "deleteBookmark")
        || ["ab-", "bf-", "ba-"]
            .iter()
            .any(|prefix| id.starts_with(prefix))
        || (method == "getMusicDirectory" && id == "2");
    match params.number::<i64>("musicFolderId")? {
        None => Ok(books),
        Some(1) if !books => Ok(false),
        Some(BOOKS_FOLDER) => Ok(true),
        _ => Err(not_found()),
    }
}

fn number(params: &Params, prefix: &str) -> Result<i64, Error> {
    params
        .require("id")?
        .strip_prefix(prefix)
        .and_then(|n| n.parse().ok())
        .ok_or_else(not_found)
}

pub(super) async fn answer(
    state: &AppState,
    me: &CurrentUser,
    method: &str,
    params: &Params,
    (headers, head): (&HeaderMap, bool),
) -> Result<Answer, Error> {
    if !me.access.libraries.contains(Library::Audiobooks) {
        return Err(Error::new(
            Code::NotAuthorized,
            "this user has no audiobook library",
        ));
    }
    let user = me.user_id;
    let data = match method {
        "stream" => {
            let file = number(params, "bf-")?;
            let asked = media::asked(params, head)?;
            let response = audio::play(state, me, None, file, asked, headers)
                .await
                .map_err(media::subsonic)?;
            return Ok(Answer::Ready(response));
        }
        "getCoverArt" => {
            let size = cover::requested_size(params)?;
            let book = if let Ok(id) = number(params, "bf-") {
                one(state, user, id).await?.book_id
            } else {
                number(params, "ab-")?
            };
            let (hash, load) = audio::image(state, book).await.map_err(media::subsonic)?;
            return Ok(Answer::Ready(
                cover::respond(
                    state,
                    melodico_core::metrics::caches::Cache::BookCover,
                    size,
                    headers,
                    hash,
                    load,
                )
                .await?,
            ));
        }
        "getBookmarks" => {
            let start = std::time::Instant::now();
            let reply = bookmarks(state, user).await;
            let result = match &reply {
                Ok(_) => Outcome::Ok,
                Err(Error {
                    code: Code::NotFound,
                    ..
                }) => Outcome::Missing,
                Err(_) => Outcome::Error,
            };
            metrics().bookmark(Api::Subsonic, Operation::Read, result, start.elapsed());
            reply?
        }
        "createBookmark" | "deleteBookmark" => {
            let file = number(params, "bf-")?;
            let position = if method == "createBookmark" {
                Some(
                    params
                        .number("position")?
                        .ok_or_else(|| Error::missing("position"))?,
                )
            } else {
                None
            };
            subsonic::bookmark(&state.db, user, file, position).await?;
            Payload::new()
        }
        "getSong" => {
            let file = one(state, user, number(params, "bf-")?).await?;
            payload(json!({"song":song(&file)}))
        }
        _ => browse::answer(state, user, method, params).await?,
    };
    Ok(Answer::Payload(data))
}

async fn one(state: &AppState, user: i64, id: i64) -> Result<Song, Error> {
    subsonic::songs(&state.db, user, Selection::File(id))
        .await?
        .pop()
        .ok_or_else(not_found)
}

fn song(file: &Song) -> Value {
    let id = format!("ab-{}", file.book_id);
    let (container, _) = audio::format(&file.path);
    let suffix = std::path::Path::new(&file.path)
        .extension()
        .and_then(|v| v.to_str())
        .map(str::to_ascii_lowercase);
    items::compact(json!({
        "id":format!("bf-{}",file.id), "isDir":false, "parent":id, "albumId":id,
        "type":"audiobook","mediaType":"song","isVideo":false,
        "title":file.title,"album":file.album,"artist":file.author,"track":file.ord+1,
        "duration":items::seconds(file.duration_ms),"created":items::iso(file.added_at),
        "contentType":content_type(container),"suffix":suffix,
        "coverArt":file.cover.then_some(&id),
        "bookmarkPosition":file.position.map(|ms|ms/1000),
    }))
}

async fn bookmarks(state: &AppState, user: i64) -> Reply {
    let listener = users::by_id(&state.db, user)
        .await
        .map_err(Error::internal)?
        .ok_or_else(not_found)?;
    let files = subsonic::songs(&state.db, user, Selection::Bookmarks).await?;
    let list: Vec<_> = files
        .iter()
        .map(|file| {
            json!({
                "username": listener.username,
                "position": file.position,
                "created": file.started_at.and_then(items::iso),
                "changed": file.updated_at.and_then(items::iso),
                "entry": song(file)
            })
        })
        .collect();
    Ok(payload(json!({"bookmarks":{"bookmark":list}})))
}

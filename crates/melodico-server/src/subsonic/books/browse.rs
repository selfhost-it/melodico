//! Each book is an album or directory. An M4B is a single song even with many chapters.

use std::collections::BTreeMap;

use melodico_core::audiobooks::subsonic::{self, Album, Selection};
use serde_json::{Value, json};

use super::{not_found, number, song};
use crate::{
    AppState,
    subsonic::{
        Params,
        browse::{letter, sort_name},
        items,
        response::{Error, Payload, Reply, payload},
    },
};

fn album(book: &Album, id3: bool) -> Value {
    let id = format!("ab-{}", book.id);
    let artist = format!("ba-{}", book.author_id);
    let mut value = items::compact(json!({
        "id":id,"name":book.title,"artist":book.author,"artistId":artist,
        "songCount":book.count,"duration":items::seconds(book.duration_ms),
        "created":items::iso(book.added_at),"coverArt":book.cover.then_some(&id),
        "genre":book.genre,"year":book.year,
    }));
    if !id3 {
        value["isDir"] = true.into();
        value["parent"] = artist.into();
        value["title"] = book.title.clone().into();
    }
    value
}

fn artist(book: &Album, count: usize) -> Value {
    json!({"id":format!("ba-{}",book.author_id),"name":book.author,"albumCount":count})
}

fn indexes(books: &[Album], articles: &str, id3: bool) -> Payload {
    let mut groups = BTreeMap::<String, Vec<Value>>::new();
    for group in books.chunk_by(|a, b| a.author_id == b.author_id) {
        let key = letter(&sort_name(&group[0].author, articles));
        groups
            .entry(key)
            .or_default()
            .push(artist(&group[0], group.len()));
    }
    let index: Vec<_> = groups
        .into_iter()
        .map(|(name, artists)| json!({"name":name,"artist":artists}))
        .collect();
    payload(if id3 {
        json!({"artists":{"index":index,"ignoredArticles":articles}})
    } else {
        let last = books
            .iter()
            .map(|book| book.added_at)
            .max()
            .unwrap_or_default();
        json!({"indexes":{"index":index,"ignoredArticles":articles,"lastModified":last*1000}})
    })
}

fn page(params: &Params, prefix: &str) -> Result<(usize, usize), Error> {
    let count = params
        .number::<usize>(&format!("{prefix}Count"))?
        .unwrap_or(20)
        .min(10_000);
    let offset = params
        .number::<usize>(&format!("{prefix}Offset"))?
        .unwrap_or(0);
    Ok((count, offset))
}

async fn search(state: &AppState, user: i64, params: &Params, books: &[Album], id3: bool) -> Reply {
    let q = params
        .get("query")
        .unwrap_or_default()
        .trim()
        .trim_matches('"')
        .trim()
        .to_lowercase();
    let (limit, offset) = page(params, "artist")?;
    let artists: Vec<_> = books
        .chunk_by(|a, b| a.author_id == b.author_id)
        .filter(|group| group[0].author.to_lowercase().contains(&q))
        .skip(offset)
        .take(limit)
        .map(|g| artist(&g[0], g.len()))
        .collect();
    let (limit, offset) = page(params, "album")?;
    let albums: Vec<_> = books
        .iter()
        .filter(|b| b.title.to_lowercase().contains(&q) || b.author.to_lowercase().contains(&q))
        .skip(offset)
        .take(limit)
        .map(|b| album(b, id3))
        .collect();
    let limit = params
        .number::<i64>("songCount")?
        .unwrap_or(20)
        .clamp(0, 10000);
    let offset = params
        .number::<i64>("songOffset")?
        .unwrap_or_default()
        .max(0);
    let files = subsonic::songs(
        &state.db,
        user,
        Selection::Search {
            query: &q,
            limit,
            offset,
        },
    )
    .await?;
    let songs: Vec<_> = files.iter().map(song).collect();
    let key = if id3 {
        "searchResult3"
    } else {
        "searchResult2"
    };
    Ok(payload(
        json!({key:{"artist":artists,"album":albums,"song":songs}}),
    ))
}

fn list(params: &Params, mut books: Vec<Album>, id3: bool) -> Reply {
    let limit = params.number::<usize>("size")?.unwrap_or(10).min(500);
    let offset = params.number::<usize>("offset")?.unwrap_or_default();
    match params.require("type")? {
        "newest" => books.sort_by_key(|book| std::cmp::Reverse(book.added_at)),
        "alphabeticalByName" => books.sort_by_cached_key(|book| book.title.to_lowercase()),
        "alphabeticalByArtist" => {}
        "byGenre" => {
            let genre = params.require("genre")?;
            books.retain(|b| b.genre.as_deref() == Some(genre));
        }
        _ => books.clear(),
    }
    let albums: Vec<_> = books
        .iter()
        .skip(offset)
        .take(limit)
        .map(|book| album(book, id3))
        .collect();
    let key = if id3 { "albumList2" } else { "albumList" };
    Ok(payload(json!({key:{"album":albums}})))
}

pub(super) async fn answer(state: &AppState, user: i64, method: &str, params: &Params) -> Reply {
    // A detail request needs only the requested author's books, including the
    // earliest one that identifies the group.
    let group = match method {
        "getArtist" => Some(number(params, "ba-")?),
        "getMusicDirectory" if params.get("id") == Some("2") => None,
        "getAlbum" | "getMusicDirectory" => {
            Some(number(params, "ab-").or_else(|_| number(params, "ba-"))?)
        }
        "getIndexes" | "getArtists" | "getAlbumList" | "getAlbumList2" | "search2" | "search3" => {
            None
        }
        _ => return Err(not_found()),
    };
    let books = subsonic::albums(&state.db, group).await?;
    let directory = method == "getMusicDirectory";
    match method {
        "getIndexes" | "getArtists" => Ok(indexes(
            &books,
            &state.site.ignored_articles,
            method == "getArtists",
        )),
        "getAlbumList" | "getAlbumList2" => list(params, books, method == "getAlbumList2"),
        "search2" | "search3" => search(state, user, params, &books, method == "search3").await,
        "getMusicDirectory" if params.get("id") == Some("2") => {
            let children: Vec<_> = books.iter().map(|b| album(b, false)).collect();
            Ok(payload(
                json!({"directory":{"id":"2","name":"Audiolibri","child":children}}),
            ))
        }
        "getArtist" | "getMusicDirectory" if params.require("id")?.starts_with("ba-") => {
            let id = number(params, "ba-")?;
            let book = books
                .iter()
                .find(|book| book.author_id == id)
                .ok_or_else(not_found)?;
            let albums: Vec<_> = books
                .iter()
                .filter(|b| b.author_id == id)
                .map(|b| album(b, !directory))
                .collect();
            let mut fields = artist(book, albums.len());
            fields[if directory { "child" } else { "album" }] = albums.into();
            let key = if directory { "directory" } else { "artist" };
            Ok(payload(json!({key:fields})))
        }
        "getAlbum" | "getMusicDirectory" => {
            let id = number(params, "ab-")?;
            let book = books
                .iter()
                .find(|book| book.id == id)
                .ok_or_else(not_found)?;
            let files = subsonic::songs(&state.db, user, Selection::Book(id)).await?;
            let mut fields = album(book, !directory);
            let songs: Vec<_> = files.iter().map(song).collect();
            fields[if directory { "child" } else { "song" }] = songs.into();
            let key = if directory { "directory" } else { "album" };
            Ok(payload(json!({key:fields})))
        }
        _ => Err(not_found()),
    }
}

//! The requests of Feishin on `/rest`, as its source sends them: version `1.13.0`, the key
//! as the password of a token salted with 12 characters, the methods posted as forms once the
//! server has `formPost`; artists, albums, playlists, favorites, ratings, streams with `format`
//! and `maxBitRate`, covers and plays. Every answer matches the `OpenSubsonic` schema of its method.

mod common;

use std::process::Command;

use common::schema::assert_valid;
use common::subsonic::{checked, ids, ids_of};
use common::{TestApp, library, now};
use md5::{Digest, Md5};
use serde_json::{Value, json};

/// The library with its files, "So What" (track 1) a FLAC of 5 s, and the credential of the app of
/// giulia, a user: `u`, `s` and `t`, as Feishin keeps it.
async fn start() -> (TestApp, String) {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    library::write_files(&app.music_dir());
    library::cover(&app.db, &app.music_dir()).await;
    let path = app
        .music_dir()
        .join("Miles Davis/Kind of Blue/01 So What.flac");
    let made = Command::new("ffmpeg")
        .args([
            "-v", "error", "-y", "-f", "lavfi", "-i", "sine=d=5", "-c:a", "flac",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let (_, client) = app.user("giulia", "user").await;
    let (_, key) = app.app_key(&client).await;
    let salt = "q7Rk2LmZ9xWp";
    let token = hex::encode(Md5::digest(format!("{key}{salt}")));
    (app, format!("u=giulia&s={salt}&t={token}"))
}

/// The answer of `method` with `query`, posted as Feishin posts it, in JSON.
async fn post(app: &TestApp, credential: &str, method: &str, query: &str) -> Value {
    let response = app
        .client
        .post(app.url(&format!("/rest/{method}.view")))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(format!("c=Feishin&f=json&v=1.13.0&{credential}&{query}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{method}");
    let body: Value = response.json().await.unwrap();
    body["subsonic-response"].clone()
}

/// [`post`], then [`checked`]: `field` of the answer, valid as `schema`.
async fn valid(
    app: &TestApp,
    credential: &str,
    method: &str,
    query: &str,
    field: &str,
    schema: &str,
) -> Value {
    checked(&post(app, credential, method, query).await, field, schema)
}

/// A request that Feishin puts in a URL for its player: `method` with `query`.
async fn url(app: &TestApp, credential: &str, method: &str, query: &str) -> reqwest::Response {
    let path = format!("/rest/{method}.view?{query}&{credential}&v=1.13.0&c=Feishin");
    let response = app.get(&path).await;
    assert_eq!(response.status(), 200, "{path}");
    response
}

#[test]
fn the_schemas_catch_a_wrong_answer() {
    let wrong = [
        json!({ "id": "tr-1", "title": "So What" }),
        json!({ "id": 1, "isDir": false, "title": "So What" }),
        json!({ "id": "tr-1", "isDir": false, "title": "So What", "created": "ieri" }),
        json!({ "id": "tr-1", "isDir": false, "title": "So What", "userRating": 6 }),
        json!({ "id": "tr-1", "isDir": false, "title": "So What", "mediaType": "film" }),
    ];
    for child in wrong {
        let checked = std::panic::catch_unwind(|| assert_valid("Child", &child));
        assert!(checked.is_err(), "{child}");
    }
    let right = json!({ "id": "tr-1", "isDir": false, "title": "So What", "created": "2026-12-09T10:00:00Z" });
    assert_valid("Child", &right);
}

#[tokio::test]
async fn feishin_browses_artists_and_albums_and_keeps_a_playlist() {
    let (app, credential) = start().await;
    let extensions = app.get("/rest/getOpenSubsonicExtensions.view?c=Feishin&f=json&v=1.13.0");
    let body: Value = extensions.await.json().await.unwrap();
    let body = &body["subsonic-response"];
    checked(body, "", "");
    let list = body["openSubsonicExtensions"].as_array().unwrap();
    for extension in list {
        assert_valid("OpenSubsonicExtension", extension);
    }
    let names: Vec<&str> = list.iter().map(|e| e["name"].as_str().unwrap()).collect();
    for name in ["apiKeyAuthentication", "formPost", "transcodeOffset"] {
        assert!(names.contains(&name), "{name}: {names:?}");
    }
    valid(&app, &credential, "ping", "", "", "").await;
    let artists = valid(&app, &credential, "getArtists", "", "artists", "ArtistsID3").await;
    let found: Vec<String> = artists["index"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|i| ids(&i["artist"]))
        .collect();
    assert_eq!(found, ["ar-1", "ar-2"]);
    let artist = valid(
        &app,
        &credential,
        "getArtist",
        "id=ar-1",
        "artist",
        "ArtistWithAlbumsID3",
    )
    .await;
    assert_eq!(ids(&artist["album"]), ["al-1"]);
    let album = valid(
        &app,
        &credential,
        "getAlbum",
        "id=al-1",
        "album",
        "AlbumID3WithSongs",
    )
    .await;
    assert_eq!(ids(&album["song"]), ["tr-1", "tr-2"]);
    // Feishin counts the songs with pages of one, then reads them 500 at a time.
    let count = "query=&artistCount=0&albumCount=0&songCount=1&songOffset=3";
    let past = valid(
        &app,
        &credential,
        "search3",
        count,
        "searchResult3",
        "SearchResult3",
    )
    .await;
    assert_eq!(ids_of(&past, "song"), Vec::<String>::new());
    let all = "query=&artistCount=0&albumCount=0&songCount=500&songOffset=0";
    let songs = valid(
        &app,
        &credential,
        "search3",
        all,
        "searchResult3",
        "SearchResult3",
    )
    .await;
    assert_eq!(ids_of(&songs, "song"), ["tr-1", "tr-2", "tr-3"]);
    assert_eq!(ids_of(&songs, "artist"), Vec::<String>::new());

    let create = "name=Notte&songId=tr-3&songId=tr-1";
    let created = valid(
        &app,
        &credential,
        "createPlaylist",
        create,
        "playlist",
        "PlaylistWithSongs",
    )
    .await;
    let id = created["id"].as_str().unwrap().to_owned();
    let playlists = valid(
        &app,
        &credential,
        "getPlaylists",
        "",
        "playlists",
        "Playlists",
    )
    .await;
    assert_eq!(ids(&playlists["playlist"]), [id.as_str()]);
    assert_eq!(playlists["playlist"][0]["songCount"], 2);
    let update = format!("playlistId={id}&songIndexToRemove=0&songIdToAdd=tr-2");
    valid(&app, &credential, "updatePlaylist", &update, "", "").await;
    let playlist = valid(
        &app,
        &credential,
        "getPlaylist",
        &format!("id={id}"),
        "playlist",
        "PlaylistWithSongs",
    )
    .await;
    assert_eq!(ids(&playlist["entry"]), ["tr-1", "tr-2"]);
    app.stop().await;
}

#[tokio::test]
async fn feishin_rates_stars_plays_and_streams() {
    let (app, credential) = start().await;
    let star = "id=tr-1&albumId=al-1&artistId=ar-1";
    valid(&app, &credential, "star", star, "", "").await;
    valid(&app, &credential, "setRating", "id=tr-1&rating=4", "", "").await;
    valid(&app, &credential, "setRating", "id=al-1&rating=5", "", "").await;
    let song = valid(&app, &credential, "getSong", "id=tr-1", "song", "Child").await;
    assert_eq!(song["userRating"], 4);
    assert!(song["starred"].is_string(), "{song}");
    let album = valid(
        &app,
        &credential,
        "getAlbum",
        "id=al-1",
        "album",
        "AlbumID3WithSongs",
    )
    .await;
    assert_eq!(album["userRating"], 5);
    valid(&app, &credential, "unstar", "id=tr-1", "", "").await;
    let starred = valid(&app, &credential, "getStarred", "", "starred", "Starred").await;
    assert_eq!(ids_of(&starred, "song"), Vec::<String>::new());
    assert_eq!(ids_of(&starred, "album"), ["al-1"]);
    assert_eq!(ids_of(&starred, "artist"), ["ar-1"]);

    for (query, expected) in [
        ("id=tr-1", "original audio/flac"),
        ("id=tr-1&format=mp3&maxBitRate=128", "mp3_128 audio/mpeg"),
        ("id=tr-1&format=mp3&maxBitRate=320", "mp3_320 audio/mpeg"),
    ] {
        let response = url(&app, &credential, "stream", query).await;
        let header = |name: &str| response.headers()[name].to_str().unwrap().to_owned();
        let found = format!("{} {}", header("x-melodico-stream"), header("content-type"));
        assert_eq!(found, expected, "{query}");
        assert!(!response.bytes().await.unwrap().is_empty(), "{query}");
    }
    let cover = url(&app, &credential, "getCoverArt", "id=al-1&size=300").await;
    assert_eq!(cover.headers()["content-type"], "image/jpeg");

    let played = format!("id=tr-1&submission=true&time={}", now() * 1000);
    valid(&app, &credential, "scrobble", &played, "", "").await;
    let song = valid(&app, &credential, "getSong", "id=tr-1", "song", "Child").await;
    assert_eq!(song["playCount"], 1);
    app.stop().await;
}

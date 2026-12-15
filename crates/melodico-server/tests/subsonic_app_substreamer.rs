//! The requests of Substreamer on `/rest`: the key as the password of
//! a salted token (`u`, `t`, `s`), the library by folder, the album lists, a stream, plays and
//! favorites. Substreamer is closed source: the sequence follows the Subsonic methods it uses. Every
//! answer matches the `OpenSubsonic` schema of its method.

mod common;

use common::subsonic::{ids, ids_of, valid};
use common::{TestApp, library, now};
use md5::{Digest, Md5};

/// The parameters of a request of Substreamer: the token of `key` salted with `salt`.
fn substreamer(key: &str, salt: &str) -> String {
    let token = hex::encode(Md5::digest(format!("{key}{salt}")));
    format!("u=giulia&t={token}&s={salt}&v=1.16.1&c=Substreamer")
}

/// The library with its files, and the key of the app of giulia, a user.
async fn start() -> (TestApp, String) {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    library::write_files(&app.music_dir());
    let (_, client) = app.user("giulia", "user").await;
    let (_, key) = app.app_key(&client).await;
    (app, key)
}

#[tokio::test]
async fn substreamer_browses_the_library_by_folder() {
    let (app, key) = start().await;
    let params = |salt| substreamer(&key, salt);
    valid(&app, "ping.view", &params("a1"), "", "").await;
    let folders = params("a2");
    let folders = valid(
        &app,
        "getMusicFolders.view",
        &folders,
        "musicFolders",
        "MusicFolders",
    )
    .await;
    assert_eq!(folders["musicFolder"][0]["id"], 1);
    let indexes = valid(&app, "getIndexes.view", &params("a3"), "indexes", "Indexes").await;
    let index = indexes["index"].as_array().unwrap();
    let letters: Vec<&str> = index.iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(letters, ["M", "N"], "main artists only: {indexes}");
    assert_eq!(ids(&indexes["index"][0]["artist"]), ["ar-1"]);
    // Substreamer asks again only when the library changed.
    let since = format!(
        "{}&ifModifiedSince={}",
        params("a4"),
        indexes["lastModified"]
    );
    let unchanged = valid(&app, "getIndexes.view", &since, "indexes", "Indexes").await;
    assert_eq!(unchanged["index"], serde_json::json!([]), "{unchanged}");

    let artist = format!("{}&id=ar-1", params("a5"));
    let artist = valid(
        &app,
        "getMusicDirectory.view",
        &artist,
        "directory",
        "Directory",
    )
    .await;
    assert_eq!(ids(&artist["child"]), ["al-1"]);
    assert_eq!(artist["child"][0]["isDir"], true);
    let album = format!("{}&id=al-1", params("a6"));
    let album = valid(
        &app,
        "getMusicDirectory.view",
        &album,
        "directory",
        "Directory",
    )
    .await;
    assert_eq!(ids(&album["child"]), ["tr-1", "tr-2"]);
    assert_eq!(album["child"][0]["parent"], "al-1");

    let newest = format!("{}&type=newest&size=20&offset=0", params("a7"));
    let newest = valid(
        &app,
        "getAlbumList2.view",
        &newest,
        "albumList2",
        "AlbumList2",
    )
    .await;
    assert_eq!(
        ids(&newest["album"]),
        ["al-2", "al-1"],
        "no album without a present track"
    );

    // Substreamer reads XML too: the same indexes.
    let xml = app
        .get(&format!("/rest/getIndexes.view?{}", params("a8")))
        .await;
    assert_eq!(xml.headers()["content-type"], "text/xml; charset=utf-8");
    let text = xml.text().await.unwrap();
    assert!(text.contains(r#"<index name="M"><artist "#), "{text}");
    assert!(text.contains(r#" id="ar-1" name="Miles Davis""#), "{text}");
    app.stop().await;
}

#[tokio::test]
async fn substreamer_plays_a_song_and_keeps_its_favorites() {
    let (app, key) = start().await;
    let params = |salt| substreamer(&key, salt);
    let stream = app
        .get(&format!("/rest/stream.view?{}&id=tr-3", params("b1")))
        .await;
    assert_eq!(stream.status(), 200);
    assert_eq!(stream.headers()["content-type"], "audio/mpeg");
    assert_eq!(stream.headers()["x-melodico-stream"], "original");
    assert_eq!(stream.bytes().await.unwrap().as_ref(), b"mp3");

    let playing = format!("{}&id=tr-3&submission=false", params("b2"));
    valid(&app, "scrobble.view", &playing, "", "").await;
    let now_playing = params("b3");
    let now_playing = valid(
        &app,
        "getNowPlaying.view",
        &now_playing,
        "nowPlaying",
        "NowPlaying",
    )
    .await;
    assert_eq!(ids(&now_playing["entry"]), ["tr-3"]);
    assert_eq!(now_playing["entry"][0]["playerName"], "Substreamer");
    let played = format!("{}&id=tr-3&time={}", params("b4"), now() * 1000);
    valid(&app, "scrobble.view", &played, "", "").await;
    let recent = format!("{}&type=recent", params("b5"));
    let recent = valid(
        &app,
        "getAlbumList2.view",
        &recent,
        "albumList2",
        "AlbumList2",
    )
    .await;
    assert_eq!(ids(&recent["album"]), ["al-2"]);
    assert_eq!(recent["album"][0]["playCount"], 1);

    let none = valid(
        &app,
        "getStarred2.view",
        &params("b6"),
        "starred2",
        "Starred2",
    )
    .await;
    assert_eq!(ids_of(&none, "song"), Vec::<String>::new());
    let star = format!("{}&id=tr-3&albumId=al-1", params("b7"));
    valid(&app, "star.view", &star, "", "").await;
    let starred = valid(
        &app,
        "getStarred2.view",
        &params("b8"),
        "starred2",
        "Starred2",
    )
    .await;
    assert_eq!(ids_of(&starred, "song"), ["tr-3"]);
    assert_eq!(ids_of(&starred, "album"), ["al-1"]);
    assert_eq!(ids_of(&starred, "artist"), Vec::<String>::new());
    app.stop().await;
}

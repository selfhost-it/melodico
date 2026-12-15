//! The requests of Symfonium on `/rest`: the key (`apiKey`), a full copy of the library
//! with `search3` and an empty query page by page, the album lists, covers in several sizes, plays
//! and the queue. Symfonium is closed source: the sequence follows the Subsonic methods it uses.
//! Every answer matches the `OpenSubsonic` schema of its method.

mod common;

use common::subsonic::{ids, ids_of, valid};
use common::{TestApp, library, now};
use image::{GenericImageView, ImageFormat};

/// The library with its files and the cover of "Kind of Blue", and the parameters of the app of
/// giulia, a user.
async fn start() -> (TestApp, String) {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    library::write_files(&app.music_dir());
    library::cover(&app.db, &app.music_dir()).await;
    let (_, client) = app.user("giulia", "user").await;
    let (_, key) = app.app_key(&client).await;
    (app, format!("v=1.16.1&c=Symfonium&apiKey={key}"))
}

/// The artists, albums and songs of `search3` with the empty query `""`, `size` of each kind
/// per page, as Symfonium copies the library: each kind goes on from where its last page ended, up
/// to the first page without an item.
async fn copy(app: &TestApp, params: &str, size: usize) -> [Vec<String>; 3] {
    let mut seen: [Vec<String>; 3] = Default::default();
    loop {
        let query = format!(
            "{params}&query=%22%22&artistCount={size}&artistOffset={}&albumCount={size}\
             &albumOffset={}&songCount={size}&songOffset={}",
            seen[0].len(),
            seen[1].len(),
            seen[2].len()
        );
        let page = valid(app, "search3", &query, "searchResult3", "SearchResult3").await;
        let mut more = false;
        for (kind, list) in ["artist", "album", "song"].into_iter().zip(&mut seen) {
            let found = ids_of(&page, kind);
            more |= !found.is_empty();
            list.extend(found);
        }
        if !more {
            return seen;
        }
    }
}

#[tokio::test]
async fn symfonium_copies_the_whole_library_page_by_page() {
    let (app, params) = start().await;
    let everything = [
        vec!["ar-1", "ar-2", "ar-3"],
        vec!["al-1", "al-2"],
        vec!["tr-1", "tr-2", "tr-3"],
    ];
    assert_eq!(copy(&app, &params, 1).await, everything);
    assert_eq!(copy(&app, &params, 500).await, everything);

    let mut albums = Vec::new();
    loop {
        let page = format!(
            "{params}&type=alphabeticalByName&size=1&offset={}",
            albums.len()
        );
        let page = valid(&app, "getAlbumList2", &page, "albumList2", "AlbumList2").await;
        let found = ids_of(&page, "album");
        if found.is_empty() {
            break;
        }
        albums.extend(found);
    }
    assert_eq!(albums, ["al-1", "al-2"]);
    app.stop().await;
}

#[tokio::test]
async fn symfonium_gets_the_covers_in_the_sizes_it_shows() {
    let (app, params) = start().await;
    let song = valid(
        &app,
        "getSong",
        &format!("{params}&id=tr-1"),
        "song",
        "Child",
    )
    .await;
    let cover = song["coverArt"].as_str().unwrap();
    assert_eq!(cover, "al-1");
    for (size, expected) in [
        ("&size=128", (128, 64)),
        ("&size=500", (512, 256)),
        ("", (800, 400)),
    ] {
        let query = format!("/rest/getCoverArt?{params}&id={cover}{size}");
        let response = app.get(&query).await;
        assert_eq!(response.status(), 200, "{query}");
        assert_eq!(response.headers()["content-type"], "image/jpeg", "{query}");
        let body = response.bytes().await.unwrap();
        let image = image::load_from_memory_with_format(&body, ImageFormat::Jpeg).unwrap();
        assert_eq!(image.dimensions(), expected, "{query}");
    }
    app.stop().await;
}

#[tokio::test]
async fn symfonium_records_plays_and_keeps_the_queue() {
    let (app, params) = start().await;
    let playing = format!("{params}&id=tr-1&submission=false");
    valid(&app, "scrobble", &playing, "", "").await;
    let now_playing = valid(&app, "getNowPlaying", &params, "nowPlaying", "NowPlaying").await;
    assert_eq!(ids(&now_playing["entry"]), ["tr-1"]);
    assert_eq!(now_playing["entry"][0]["playerName"], "Symfonium");
    // Symfonium sends a play again when it was offline: it counts once.
    let played = format!("{params}&id=tr-1&time={}", now() * 1000);
    valid(&app, "scrobble", &played, "", "").await;
    valid(&app, "scrobble", &played, "", "").await;
    let song = valid(
        &app,
        "getSong",
        &format!("{params}&id=tr-1"),
        "song",
        "Child",
    )
    .await;
    assert_eq!(song["playCount"], 1);

    let queue = format!("{params}&id=tr-1&id=tr-3&id=tr-2&current=tr-3&position=12000");
    valid(&app, "savePlayQueue", &queue, "", "").await;
    let queue = valid(&app, "getPlayQueue", &params, "playQueue", "PlayQueue").await;
    assert_eq!(ids(&queue["entry"]), ["tr-1", "tr-3", "tr-2"]);
    assert_eq!(queue["current"], "tr-3");
    assert_eq!(queue["position"], 12_000);
    assert_eq!(queue["changedBy"], "Symfonium");
    app.stop().await;
}

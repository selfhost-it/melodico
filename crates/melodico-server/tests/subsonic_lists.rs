//! The lists of albums on `/rest`: `getAlbum`, `getSong`, `getAlbumList` and
//! `getAlbumList2` with every type.

mod common;

use common::subsonic::{app_of, call, ids};
use common::{TestApp, library};
use serde_json::json;

/// The albums of `getAlbumList2` with `query` (`type=...`).
async fn list(app: &TestApp, params: &str, query: &str) -> Vec<String> {
    let found = call(app, "getAlbumList2", &format!("{params}&{query}")).await;
    assert_eq!(found["status"], "ok", "{query}: {found}");
    ids(&found["albumList2"]["album"])
}

#[tokio::test]
async fn every_album_list_type_orders_the_albums_with_a_present_track() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (id, params) = app_of(&app, "giulia", "user").await;
    let (_, other) = app_of(&app, "bruno", "user").await;
    library::rate(&app.db, id, "album", 1, 3).await;
    library::rate(&app.db, id, "album", 2, 5).await;
    library::favor(&app.db, id, "album", 1).await;
    for (track, at) in [(1, 100), (1, 200), (3, 500)] {
        library::play(&app.db, id, track, at).await;
    }

    let both = ["al-1", "al-2"];
    for (query, expected) in [
        ("type=newest", vec!["al-2", "al-1"]),
        ("type=newest&size=1&offset=1", vec!["al-1"]),
        ("type=alphabeticalByName", both.to_vec()),
        ("type=alphabeticalByArtist", both.to_vec()),
        ("type=highest", vec!["al-2", "al-1"]),
        ("type=frequent", vec!["al-1", "al-2"]),
        ("type=recent", vec!["al-2", "al-1"]),
        ("type=starred", vec!["al-1"]),
        ("type=byYear&fromYear=1960&toYear=1970", vec!["al-2"]),
        (
            "type=byYear&fromYear=2000&toYear=1900",
            vec!["al-2", "al-1"],
        ),
        ("type=byGenre&genre=Soul", vec!["al-2"]),
        ("type=byGenre&genre=jazz", both.to_vec()),
    ] {
        assert_eq!(list(&app, &params, query).await, expected, "{query}");
    }
    let mut random = list(&app, &params, "type=random").await;
    random.sort();
    assert_eq!(
        random, both,
        "the album without a present track is left out"
    );
    for query in [
        "type=highest",
        "type=frequent",
        "type=recent",
        "type=starred",
    ] {
        assert_eq!(
            list(&app, &other, query).await,
            Vec::<String>::new(),
            "{query} of another user"
        );
    }

    for (query, code) in [
        ("type=byYear&fromYear=1960", 10),
        ("type=byGenre", 10),
        ("type=popular", 0),
        ("size=10", 10),
        ("type=newest&size=dieci", 0),
    ] {
        let failed = call(&app, "getAlbumList2", &format!("{params}&{query}")).await;
        assert_eq!(failed["error"]["code"], code, "{query}");
    }

    let folders = call(&app, "getAlbumList", &format!("{params}&type=newest")).await;
    let folder = &folders["albumList"]["album"][1];
    assert_eq!(folder["id"], "al-1");
    assert_eq!(
        (folder["isDir"].clone(), folder["title"].clone()),
        (json!(true), json!("Kind of Blue"))
    );
    assert_eq!(folder["parent"], "ar-1");
    app.stop().await;
}

#[tokio::test]
async fn an_album_has_its_songs_and_the_open_subsonic_fields() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (id, params) = app_of(&app, "giulia", "user").await;
    library::rate(&app.db, id, "album", 2, 4).await;
    library::favor(&app.db, id, "album", 2).await;
    library::play(&app.db, id, 3, 1_000_000).await;

    let found = call(&app, "getAlbum", &format!("{params}&id=al-2")).await;
    let album = &found["album"];
    for (field, value) in [
        ("id", json!("al-2")),
        ("name", json!("Pastel Blues")),
        ("artist", json!("Nina Simone")),
        ("artistId", json!("ar-2")),
        ("artists", json!([{ "id": "ar-2", "name": "Nina Simone" }])),
        ("displayArtist", json!("Nina Simone")),
        ("year", json!(1965)),
        ("genre", json!("Soul")),
        ("genres", json!([{ "name": "Soul" }, { "name": "Jazz" }])),
        ("songCount", json!(1)),
        ("duration", json!(600)),
        ("userRating", json!(4)),
        ("playCount", json!(1)),
        ("played", json!("1970-01-12T13:46:40Z")),
        ("created", json!("1970-01-01T00:03:20Z")),
        ("isCompilation", json!(false)),
    ] {
        assert_eq!(album[field], value, "{field}: {album}");
    }
    assert!(album["starred"].as_str().unwrap().ends_with('Z'));
    assert_eq!(ids(&album["song"]), ["tr-3"]);
    let song = &album["song"][0];
    assert_eq!(
        song["genres"],
        json!([{ "name": "Soul" }, { "name": "Jazz" }])
    );
    assert_eq!(
        (song["samplingRate"].clone(), song["suffix"].clone()),
        (json!(44100), json!("mp3"))
    );
    assert!(
        song.get("bitDepth").is_none(),
        "an MP3 has no bit depth: {song}"
    );

    let one = call(&app, "getSong", &format!("{params}&id=tr-1")).await;
    assert_eq!(one["song"]["title"], "So What");
    assert_eq!(
        one["song"]["channelCount"],
        json!(null),
        "unknown channels are left out"
    );
    for (method, id) in [
        ("getAlbum", "al-3"),
        ("getAlbum", "tr-1"),
        ("getSong", "tr-4"),
        ("getSong", "al-1"),
    ] {
        let missing = call(&app, method, &format!("{params}&id={id}")).await;
        assert_eq!(missing["error"]["code"], 70, "{method} {id}");
    }

    let xml = app
        .get(&format!("/rest/getAlbum?{params}&id=al-2"))
        .await
        .text()
        .await
        .unwrap();
    assert!(
        xml.contains(r#"<genres name="Soul"/><genres name="Jazz"/>"#),
        "{xml}"
    );
    app.stop().await;
}

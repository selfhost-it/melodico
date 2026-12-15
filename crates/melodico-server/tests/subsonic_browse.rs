//! Browsing on `/rest`: indexes, artists, folders and genres.

mod common;

use std::collections::BTreeSet;

use common::subsonic::{app_of, call};
use common::{TestApp, library};
use melodico_server::Site;
use serde_json::{Value, json};

/// The names of the artists of each letter of an index.
fn letters(index: &Value) -> Vec<(String, Vec<String>)> {
    let letters = index.as_array().unwrap().iter();
    letters
        .map(|letter| {
            let names = letter["artist"].as_array().unwrap().iter();
            let names = names.map(|a| a["name"].as_str().unwrap().to_owned());
            (letter["name"].as_str().unwrap().to_owned(), names.collect())
        })
        .collect()
}

#[tokio::test]
async fn the_indexes_list_the_main_artists_by_letter_without_guests() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (id, params) = app_of(&app, "giulia", "user").await;
    library::favor(&app.db, id, "artist", 1).await;
    library::rate(&app.db, id, "artist", 1, 4).await;

    let artists = call(&app, "getArtists", &params).await;
    assert_eq!(artists["status"], "ok", "{artists}");
    let expected = vec![
        ("M".to_owned(), vec!["Miles Davis".to_owned()]),
        ("N".to_owned(), vec!["Nina Simone".to_owned()]),
    ];
    assert_eq!(
        letters(&artists["artists"]["index"]),
        expected,
        "John Coltrane is only a guest"
    );
    assert_eq!(
        artists["artists"]["ignoredArticles"],
        "The El La Los Las Le Les Il Lo Gli"
    );
    let miles = &artists["artists"]["index"][0]["artist"][0];
    assert_eq!(miles["id"], "ar-1");
    assert_eq!(
        (miles["albumCount"].clone(), miles["userRating"].clone()),
        (json!(1), json!(4))
    );
    assert!(miles["starred"].as_str().unwrap().ends_with('Z'), "{miles}");

    let indexes = call(&app, "getIndexes", &params).await;
    assert_eq!(letters(&indexes["indexes"]["index"]), expected);
    let modified = indexes["indexes"]["lastModified"].as_i64().unwrap();
    assert!(modified > 0);
    let since = call(
        &app,
        "getIndexes",
        &format!("{params}&ifModifiedSince={modified}"),
    )
    .await;
    assert_eq!(
        since["indexes"]["index"],
        json!([]),
        "nothing changed since"
    );
    let invalid = call(
        &app,
        "getIndexes",
        &format!("{params}&ifModifiedSince=ieri"),
    )
    .await;
    assert_eq!(invalid["error"]["code"], 0);

    let xml = app
        .get(&format!("/rest/getArtists.view?{params}"))
        .await
        .text()
        .await
        .unwrap();
    let miles = r#"<index name="M"><artist albumCount="1" id="ar-1" name="Miles Davis" starred=""#;
    assert!(xml.contains(miles), "{xml}");
    app.stop().await;
}

#[tokio::test]
async fn the_ignored_articles_come_from_the_configuration() {
    let site = Site {
        ignored_articles: "Nina".to_owned(),
        ..Site::default()
    };
    let app = TestApp::start_with(site).await;
    library::load(&app.db).await;
    let (_, params) = app_of(&app, "giulia", "user").await;
    let artists = call(&app, "getArtists", &params).await;
    assert_eq!(artists["artists"]["ignoredArticles"], "Nina");
    let index = letters(&artists["artists"]["index"]);
    assert_eq!(index[1], ("S".to_owned(), vec!["Nina Simone".to_owned()]));
    app.stop().await;
}

#[tokio::test]
async fn an_artist_has_its_albums_and_a_folder_its_songs() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (id, params) = app_of(&app, "giulia", "user").await;
    library::play(&app.db, id, 1, 1_000_000).await;
    library::rate(&app.db, id, "track", 1, 5).await;

    let artist = call(&app, "getArtist", &format!("{params}&id=ar-1")).await;
    let album = &artist["artist"]["album"][0];
    assert_eq!(artist["artist"]["name"], "Miles Davis");
    assert_eq!(
        (album["id"].clone(), album["name"].clone()),
        (json!("al-1"), json!("Kind of Blue"))
    );
    assert_eq!(album["songCount"], 2);
    assert_eq!(album["genres"], json!([{ "name": "Jazz" }]));
    let guest = call(&app, "getArtist", &format!("{params}&id=ar-3")).await;
    assert_eq!(guest["artist"]["album"], json!([]), "a guest has no album");

    let folder = call(&app, "getMusicDirectory", &format!("{params}&id=ar-1")).await;
    let child = &folder["directory"]["child"][0];
    assert_eq!(
        (child["isDir"].clone(), child["title"].clone()),
        (json!(true), json!("Kind of Blue"))
    );
    assert_eq!(child["parent"], "ar-1");

    let folder = call(&app, "getMusicDirectory", &format!("{params}&id=al-1")).await;
    assert_eq!(folder["directory"]["parent"], "ar-1");
    let songs = folder["directory"]["child"].as_array().unwrap();
    assert_eq!(songs.len(), 2);
    let so_what = &songs[0];
    for (field, value) in [
        ("id", json!("tr-1")),
        ("parent", json!("al-1")),
        ("isDir", json!(false)),
        ("title", json!("So What")),
        ("artist", json!("Miles Davis feat. John Coltrane")),
        ("displayArtist", json!("Miles Davis feat. John Coltrane")),
        (
            "artists",
            json!([{ "id": "ar-1", "name": "Miles Davis" }, { "id": "ar-3", "name": "John Coltrane" }]),
        ),
        (
            "albumArtists",
            json!([{ "id": "ar-1", "name": "Miles Davis" }]),
        ),
        ("displayAlbumArtist", json!("Miles Davis")),
        ("genres", json!([{ "name": "Jazz" }])),
        ("bitDepth", json!(24)),
        ("samplingRate", json!(96000)),
        ("bitRate", json!(2900)),
        ("duration", json!(540)),
        ("suffix", json!("flac")),
        ("contentType", json!("audio/flac")),
        ("userRating", json!(5)),
        ("playCount", json!(1)),
        ("played", json!("1970-01-12T13:46:40Z")),
        ("albumId", json!("al-1")),
        ("artistId", json!("ar-1")),
        ("mediaType", json!("song")),
    ] {
        assert_eq!(so_what[field], value, "{field}: {so_what}");
    }
    assert!(
        so_what.get("starred").is_none(),
        "not a favorite: {so_what}"
    );

    for id in ["tr-1", "al-3", "ar-99", "xx-1", "1"] {
        let missing = call(&app, "getMusicDirectory", &format!("{params}&id={id}")).await;
        assert_eq!(
            missing["error"]["code"], 70,
            "{id}: an album without present tracks is not found"
        );
    }
    let missing = call(&app, "getMusicDirectory", &params).await;
    assert_eq!(missing["error"]["code"], 10);
    app.stop().await;
}

#[tokio::test]
async fn the_genres_count_their_songs_and_albums() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, params) = app_of(&app, "giulia", "user").await;
    let genres = call(&app, "getGenres", &params).await;
    assert_eq!(
        genres["genres"]["genre"],
        json!([
            { "value": "Jazz", "songCount": 3, "albumCount": 2 },
            { "value": "Soul", "songCount": 1, "albumCount": 1 },
        ])
    );
    let xml = app
        .get(&format!("/rest/getGenres?{params}"))
        .await
        .text()
        .await
        .unwrap();
    assert!(
        xml.contains(r#"<genre albumCount="2" songCount="3">Jazz</genre>"#),
        "{xml}"
    );
    app.stop().await;
}

#[tokio::test]
async fn browsing_needs_the_music_library() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (id, params) = app_of(&app, "giulia", "user").await;
    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    for method in [
        "getIndexes",
        "getArtists",
        "getArtist",
        "getMusicDirectory",
        "getGenres",
    ] {
        let refused = call(&app, method, &format!("{params}&id=ar-1")).await;
        assert_eq!(refused["error"]["code"], 50, "{method}");
    }
    assert_eq!(call(&app, "getNothing", &params).await["error"]["code"], 0);
    app.stop().await;
}

#[tokio::test]
async fn the_edge_library_indexes_its_main_artists_and_no_guest() {
    let app = TestApp::start().await;
    synthlib::edge::build(&app.music_dir()).unwrap();
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    let (_, params) = app_of(&app, "giulia", "user").await;
    let artists = call(&app, "getArtists", &params).await;
    let indexed: Vec<String> = letters(&artists["artists"]["index"])
        .into_iter()
        .flat_map(|(_, names)| names)
        .collect();
    let main: BTreeSet<String> =
        sqlx::query_scalar("SELECT name FROM artists WHERE album_count > 0")
            .fetch_all(app.db.read())
            .await
            .unwrap()
            .into_iter()
            .collect();
    assert_eq!(indexed.len(), main.len(), "each artist once: {indexed:?}");
    assert_eq!(indexed.iter().cloned().collect::<BTreeSet<_>>(), main);
    let guests: Vec<String> =
        sqlx::query_scalar("SELECT name FROM artists WHERE album_count = 0 AND featured_count > 0")
            .fetch_all(app.db.read())
            .await
            .unwrap();
    assert!(!guests.is_empty(), "the edge library has guests");
    for guest in guests {
        assert!(!indexed.contains(&guest), "{guest} is only a guest");
    }

    // Every album of every artist lists its present songs.
    let albums: Vec<(i64, i64)> =
        sqlx::query_as("SELECT id, track_count FROM albums WHERE track_count > 0")
            .fetch_all(app.db.read())
            .await
            .unwrap();
    assert_ne!(albums.len(), 0, "the edge library has albums");
    for (album, songs) in albums {
        let folder = call(
            &app,
            "getMusicDirectory",
            &format!("{params}&id=al-{album}"),
        )
        .await;
        let child = folder["directory"]["child"].as_array().unwrap();
        assert_eq!(i64::try_from(child.len()).unwrap(), songs, "al-{album}");
    }
    app.stop().await;
}

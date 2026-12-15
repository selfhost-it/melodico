//! Songs and artists on `/rest`: random songs, songs of a genre, favorites, top songs,
//! similar songs, and the information on artists and albums.

mod common;

use std::collections::BTreeSet;

use common::subsonic::{app_of, call, ids};
use common::{TestApp, library};
use serde_json::json;

/// The songs of the answer of `method` with `query`, under `key`, as a set.
async fn songs(
    app: &TestApp,
    params: &str,
    method: &str,
    query: &str,
    key: &str,
) -> BTreeSet<String> {
    let found = call(app, method, &format!("{params}&{query}")).await;
    assert_eq!(found["status"], "ok", "{method} {query}: {found}");
    ids(&found[key]["song"]).into_iter().collect()
}

fn set(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[tokio::test]
async fn random_songs_and_songs_of_a_genre() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (id, params) = app_of(&app, "giulia", "user").await;
    let random = |query| songs(&app, &params, "getRandomSongs", query, "randomSongs");
    assert_eq!(random("size=10").await, set(&["tr-1", "tr-2", "tr-3"]));
    assert_eq!(random("size=1").await.len(), 1);
    assert_eq!(random("genre=soul").await, set(&["tr-3"]));
    assert_eq!(random("fromYear=1960").await, set(&["tr-3"]));
    assert_eq!(random("toYear=1960").await, set(&["tr-1", "tr-2"]));
    sqlx::query("INSERT INTO disabled_tracks (user_id, track_id) VALUES (?, 1)")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(
        random("").await,
        set(&["tr-2", "tr-3"]),
        "a disabled song is not played"
    );

    let by_genre = call(&app, "getSongsByGenre", &format!("{params}&genre=Jazz")).await;
    assert_eq!(
        ids(&by_genre["songsByGenre"]["song"]),
        ["tr-1", "tr-2", "tr-3"]
    );
    let page = call(
        &app,
        "getSongsByGenre",
        &format!("{params}&genre=Jazz&count=1&offset=1"),
    )
    .await;
    assert_eq!(ids(&page["songsByGenre"]["song"]), ["tr-2"]);
    let missing = call(&app, "getSongsByGenre", &params).await;
    assert_eq!(missing["error"]["code"], 10);
    app.stop().await;
}

#[tokio::test]
async fn favorites_top_songs_and_similar_songs() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (id, params) = app_of(&app, "giulia", "user").await;
    library::favor(&app.db, id, "artist", 2).await;
    library::favor(&app.db, id, "album", 1).await;
    library::favor(&app.db, id, "track", 3).await;
    library::favor(&app.db, id, "track", 4).await;
    for (track, at) in [(2, 100), (2, 200), (1, 300)] {
        library::play(&app.db, id, track, at).await;
    }

    let starred = call(&app, "getStarred2", &params).await["starred2"].clone();
    assert_eq!(ids(&starred["artist"]), ["ar-2"]);
    assert_eq!(ids(&starred["album"]), ["al-1"]);
    assert_eq!(
        ids(&starred["song"]),
        ["tr-3"],
        "a missing song is left out"
    );
    let folders = call(&app, "getStarred", &params).await;
    assert_eq!(folders["starred"]["album"][0]["isDir"], true);

    let top = call(&app, "getTopSongs", &format!("{params}&artist=miles davis")).await;
    assert_eq!(
        ids(&top["topSongs"]["song"]),
        ["tr-2", "tr-1"],
        "the most played first"
    );
    let none = call(&app, "getTopSongs", &format!("{params}&artist=Nina Simone")).await;
    assert_eq!(none["topSongs"]["song"], json!([]), "no play yet");

    let similar = |query| songs(&app, &params, "getSimilarSongs2", query, "similarSongs2");
    assert_eq!(
        similar("id=tr-3").await,
        set(&["tr-1", "tr-2"]),
        "not the song itself"
    );
    assert_eq!(similar("id=tr-1").await, set(&["tr-2", "tr-3"]));
    assert_eq!(similar("id=al-2").await, set(&["tr-1", "tr-2", "tr-3"]));
    assert_eq!(similar("id=ar-1&count=1").await.len(), 1);
    let folders = songs(&app, &params, "getSimilarSongs", "id=ar-2", "similarSongs").await;
    assert_eq!(folders, set(&["tr-1", "tr-2", "tr-3"]));
    for id in ["tr-4", "al-3", "ar-99"] {
        let missing = call(&app, "getSimilarSongs2", &format!("{params}&id={id}")).await;
        assert_eq!(missing["error"]["code"], 70, "{id}");
    }
    app.stop().await;
}

#[tokio::test]
async fn artists_and_albums_have_similar_artists_and_images() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, params) = app_of(&app, "giulia", "user").await;
    let info = |method: &'static str, id: &'static str| {
        let params = params.clone();
        let app = &app;
        async move { call(app, method, &format!("{params}&id={id}")).await }
    };

    let nina = info("getArtistInfo2", "ar-2").await["artistInfo2"].clone();
    assert_eq!(nina["biography"], "");
    assert_eq!(ids(&nina["similarArtist"]), ["ar-1"], "they share Jazz");
    assert!(nina.get("largeImageUrl").is_none(), "no image: {nina}");
    let miles = info("getArtistInfo", "ar-1").await["artistInfo"].clone();
    assert_eq!(ids(&miles["similarArtist"]), ["ar-2"]);

    sqlx::raw_sql(
        "UPDATE artists SET image_ref = 'ar1.jpg' WHERE id = 1;
                   UPDATE albums SET cover_hash = 'c0' WHERE id = 1;",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let miles = info("getArtistInfo2", "ar-1").await["artistInfo2"].clone();
    let key = params.split("apiKey=").nth(1).unwrap();
    let url = miles["largeImageUrl"].as_str().unwrap();
    assert!(url.starts_with("http://127.0.0.1:"), "{url}");
    let query = format!("/rest/getCoverArt?apiKey={key}&c=Symfonium&v=1.16.1&id=ar-1&size=1200");
    assert!(url.ends_with(&query), "{url}");

    let album = info("getAlbumInfo2", "al-1").await["albumInfo"].clone();
    assert_eq!(album["notes"], "");
    assert!(
        album["smallImageUrl"]
            .as_str()
            .unwrap()
            .ends_with("id=al-1&size=300")
    );
    let plain = info("getAlbumInfo", "al-2").await["albumInfo"].clone();
    assert_eq!(plain, json!({ "notes": "" }), "no cover");
    for (method, id) in [
        ("getArtistInfo2", "al-1"),
        ("getAlbumInfo", "ar-1"),
        ("getAlbumInfo2", "al-3"),
    ] {
        assert_eq!(info(method, id).await["error"]["code"], 70, "{method} {id}");
    }

    let xml = app
        .get(&format!("/rest/getArtistInfo2?{params}&id=ar-2"))
        .await
        .text()
        .await
        .unwrap();
    assert!(
        xml.contains("<artistInfo2><biography></biography><similarArtist"),
        "{xml}"
    );
    let xml = app
        .get(&format!("/rest/getAlbumInfo?{params}&id=al-1"))
        .await
        .text()
        .await
        .unwrap();
    assert!(xml.contains("<largeImageUrl>http://"), "{xml}");
    app.stop().await;
}

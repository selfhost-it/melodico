//! The playlists of the apps on `/rest`: the owner makes and changes them, another
//! user sees the shared ones read-only, a smart playlist is computed with the data of its owner
//! and read-only, and each change needs its permission.

mod common;

use common::subsonic::{app_of, call, ids};
use common::{TestApp, library};
use melodico_core::playlists::{self, Edit};
use serde_json::{Value, json};

/// The answer of `method` with `query` for the app of `params`, which must be ok.
async fn ok(app: &TestApp, params: &str, method: &str, query: &str) -> Value {
    let answer = call(app, method, &format!("{params}&{query}")).await;
    assert_eq!(answer["status"], "ok", "{method} {query}: {answer}");
    answer
}

/// The error code of `method` with `query` for the app of `params`.
async fn code(app: &TestApp, params: &str, method: &str, query: &str) -> Value {
    let answer = call(app, method, &format!("{params}&{query}")).await;
    answer["error"]["code"].clone()
}

/// The songs of the playlist `id` for the app of `params`.
async fn songs(app: &TestApp, params: &str, id: &str) -> Vec<String> {
    let found = ok(app, params, "getPlaylist", &format!("id={id}")).await;
    ids(&found["playlist"]["entry"])
}

/// The playlist `id` in `getPlaylists` for the app of `params`, if it is there.
async fn listed(app: &TestApp, params: &str, id: &str) -> Option<Value> {
    let found = ok(app, params, "getPlaylists", "").await;
    let list = found["playlists"]["playlist"].as_array().unwrap().clone();
    list.into_iter().find(|p| p["id"] == id)
}

#[tokio::test]
async fn the_owner_makes_changes_and_deletes_a_playlist() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, giulia) = app_of(&app, "giulia", "user").await;
    let query = "name=Viaggio&songId=tr-1&songId=tr-3&songId=tr-1";
    let made = ok(&app, &giulia, "createPlaylist", query).await;
    let playlist = &made["playlist"];
    let id = playlist["id"].as_str().unwrap().to_owned();
    assert!(id.starts_with("pl-"), "{id}");
    for (field, value) in [
        ("name", json!("Viaggio")),
        ("owner", json!("giulia")),
        ("public", json!(false)),
        ("readonly", json!(false)),
        ("songCount", json!(3)),
        ("duration", json!(1680)),
    ] {
        assert_eq!(playlist[field], value, "{field}: {playlist}");
    }
    assert!(playlist["created"].as_str().unwrap().ends_with('Z'));
    assert_eq!(ids(&playlist["entry"]), ["tr-1", "tr-3", "tr-1"]);
    let twice = &playlist["entry"][2]["artist"];
    assert_eq!(
        twice, "Miles Davis feat. John Coltrane",
        "a song twice has its artists"
    );

    let query = format!("playlistId={id}&name=Strada&comment=In macchina&songIdToAdd=tr-2");
    let changed = ok(&app, &giulia, "updatePlaylist", &query).await;
    assert_eq!(changed.get("playlist"), None, "an empty answer");
    let found = listed(&app, &giulia, &id).await.unwrap();
    assert_eq!(
        (&found["name"], &found["comment"], &found["songCount"]),
        (&json!("Strada"), &json!("In macchina"), &json!(4))
    );
    assert_eq!(
        songs(&app, &giulia, &id).await,
        ["tr-1", "tr-3", "tr-1", "tr-2"]
    );

    // The apps count the songs they got: a missing track is not one of them.
    sqlx::query("UPDATE tracks SET missing_since = 1 WHERE id = 3")
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(songs(&app, &giulia, &id).await, ["tr-1", "tr-1", "tr-2"]);
    let query =
        format!("playlistId={id}&songIndexToRemove=2&songIndexToRemove=0&songIndexToRemove=2");
    let failed = format!("{query}&name=Never&songIdToAdd=tr-2&songIdToAdd=tr-4");
    assert_eq!(code(&app, &giulia, "updatePlaylist", &failed).await, 70);
    assert_eq!(songs(&app, &giulia, &id).await, ["tr-1", "tr-1", "tr-2"]);
    assert_eq!(listed(&app, &giulia, &id).await.unwrap()["name"], "Strada");
    ok(&app, &giulia, "updatePlaylist", &query).await;
    sqlx::query("UPDATE tracks SET missing_since = NULL WHERE id = 3")
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(songs(&app, &giulia, &id).await, ["tr-3", "tr-1"]);
    for query in [
        format!("playlistId={id}&songIndexToRemove=2"),
        format!("playlistId={id}&songIndexToRemove=uno"),
        format!("playlistId={id}&public=forse"),
    ] {
        assert_eq!(
            code(&app, &giulia, "updatePlaylist", &query).await,
            0,
            "{query}"
        );
    }
    let query = format!("playlistId={id}&songIdToAdd=tr-4");
    assert_eq!(
        code(&app, &giulia, "updatePlaylist", &query).await,
        70,
        "a missing song"
    );
    assert_eq!(
        songs(&app, &giulia, &id).await,
        ["tr-3", "tr-1"],
        "a refused change changes nothing"
    );

    let query = format!("playlistId={id}&songId=tr-2&songId=tr-2");
    let replaced = ok(&app, &giulia, "createPlaylist", &query).await;
    assert_eq!(ids(&replaced["playlist"]["entry"]), ["tr-2", "tr-2"]);
    assert_eq!(replaced["playlist"]["name"], "Strada");

    ok(&app, &giulia, "deletePlaylist", &format!("id={id}")).await;
    assert_eq!(
        code(&app, &giulia, "getPlaylist", &format!("id={id}")).await,
        70
    );
    app.stop().await;
}

#[tokio::test]
async fn others_see_a_shared_playlist_read_only_and_each_change_needs_its_permission() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, giulia) = app_of(&app, "giulia", "user").await;
    let (bruno_id, bruno) = app_of(&app, "bruno", "user").await;
    let (_, lia) = app_of(&app, "lia", "listener").await;
    let made = ok(&app, &giulia, "createPlaylist", "name=Shared&songId=tr-1").await;
    let shared = made["playlist"]["id"].as_str().unwrap().to_owned();
    let made = ok(&app, &giulia, "createPlaylist", "name=Private&songId=tr-2").await;
    let private = made["playlist"]["id"].as_str().unwrap().to_owned();
    ok(
        &app,
        &giulia,
        "updatePlaylist",
        &format!("playlistId={shared}&public=true"),
    )
    .await;

    for viewer in [&bruno, &lia] {
        let found = listed(&app, viewer, &shared).await.unwrap();
        assert_eq!(
            (&found["owner"], &found["public"], &found["readonly"]),
            (&json!("giulia"), &json!(true), &json!(true))
        );
        assert_eq!(songs(&app, viewer, &shared).await, ["tr-1"]);
        assert_eq!(listed(&app, viewer, &private).await, None);
        let query = format!("id={private}");
        assert_eq!(code(&app, viewer, "getPlaylist", &query).await, 70);
    }
    for (method, query) in [
        ("updatePlaylist", format!("playlistId={shared}&name=Mine")),
        (
            "updatePlaylist",
            format!("playlistId={shared}&songIndexToRemove=0"),
        ),
        (
            "updatePlaylist",
            format!("playlistId={shared}&songIdToAdd=tr-2"),
        ),
        ("createPlaylist", format!("playlistId={shared}&songId=tr-2")),
        ("deletePlaylist", format!("id={shared}")),
    ] {
        assert_eq!(
            code(&app, &bruno, method, &query).await,
            50,
            "{method} {query}"
        );
    }
    let query = format!("playlistId={private}&name=Mine");
    assert_eq!(code(&app, &bruno, "updatePlaylist", &query).await, 70);
    assert_eq!(
        songs(&app, &giulia, &shared).await,
        ["tr-1"],
        "nothing changed"
    );
    assert_eq!(
        code(&app, &lia, "createPlaylist", "name=Mine").await,
        50,
        "a listener"
    );

    sqlx::query(r#"UPDATE users SET perm_overrides = '{"share_playlists": false}' WHERE id = ?"#)
        .bind(bruno_id)
        .execute(app.db.write())
        .await
        .unwrap();
    let made = ok(&app, &bruno, "createPlaylist", "name=Bruno").await;
    let own = made["playlist"]["id"].as_str().unwrap().to_owned();
    let query = format!("playlistId={own}&public=true");
    assert_eq!(code(&app, &bruno, "updatePlaylist", &query).await, 50);
    ok(
        &app,
        &bruno,
        "updatePlaylist",
        &format!("playlistId={own}&name=Bruno 2"),
    )
    .await;
    app.stop().await;
}

#[tokio::test]
async fn a_smart_playlist_is_computed_with_the_data_of_its_owner_and_read_only() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (giulia_id, giulia) = app_of(&app, "giulia", "user").await;
    let (_, bruno) = app_of(&app, "bruno", "user").await;
    library::rate(&app.db, giulia_id, "track", 3, 5).await;
    library::rate(&app.db, giulia_id, "track", 1, 4).await;
    let rules = json!({ "v": 1, "match": "all", "order": "title",
                        "rules": [{ "field": "artist", "op": "is", "value": [2,3] },
                                  { "field": "rating", "op": "gte", "value": 4 }] });
    let rules = serde_json::from_value(rules).unwrap();
    let smart = playlists::smart::create(&app.db, giulia_id, "Best", "Top", &rules)
        .await
        .unwrap();
    let share = Edit {
        shared: Some(true),
        ..Edit::default()
    };
    playlists::update(&app.db, giulia_id, smart, &share)
        .await
        .unwrap();
    let id = format!("pl-{smart}");

    for viewer in [&giulia, &bruno] {
        let found = listed(&app, viewer, &id).await.unwrap();
        assert_eq!(
            (&found["comment"], &found["readonly"], &found["songCount"]),
            (&json!("Smart"), &json!(true), &json!(2))
        );
        let found = ok(&app, viewer, "getPlaylist", &format!("id={id}")).await;
        assert_eq!(
            ids(&found["playlist"]["entry"]),
            ["tr-3", "tr-1"],
            "by title"
        );
        assert_eq!(found["playlist"]["readonly"], true);
    }
    for viewer in [&giulia, &bruno] {
        for (method, query) in [
            ("updatePlaylist", format!("playlistId={id}&name=Mine")),
            (
                "updatePlaylist",
                format!("playlistId={id}&songIdToAdd=tr-2"),
            ),
            (
                "updatePlaylist",
                format!("playlistId={id}&songIndexToRemove=0"),
            ),
            ("createPlaylist", format!("playlistId={id}&songId=tr-2")),
            ("deletePlaylist", format!("id={id}")),
        ] {
            assert_eq!(
                code(&app, viewer, method, &query).await,
                50,
                "{method} {query}"
            );
        }
    }
    assert_eq!(listed(&app, &giulia, &id).await.unwrap()["name"], "Best");
    app.stop().await;
}

#[tokio::test]
async fn a_playlist_with_a_cover_has_it_in_the_apps() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, giulia) = app_of(&app, "giulia", "user").await;
    let made = ok(&app, &giulia, "createPlaylist", "name=Cover").await;
    let id = made["playlist"]["id"].as_str().unwrap().to_owned();
    assert_eq!(made["playlist"].get("coverArt"), None, "no cover yet");
    assert_eq!(
        code(&app, &giulia, "getCoverArt", &format!("id={id}")).await,
        70
    );

    let image = image::RgbImage::from_pixel(32, 32, image::Rgb([200, 40, 40]));
    let mut jpeg = std::io::Cursor::new(Vec::new());
    image.write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
    let hash = "ab".repeat(32);
    let covers = app.data_dir().join("playlists/covers");
    std::fs::create_dir_all(&covers).unwrap();
    std::fs::write(covers.join(format!("{hash}.jpg")), jpeg.into_inner()).unwrap();
    let number: i64 = id.trim_start_matches("pl-").parse().unwrap();
    sqlx::query(
        "UPDATE playlists SET cover_kind = 'upload', cover_ref = ? || '.jpg', cover_hash = ?
         WHERE id = ?",
    )
    .bind(&hash)
    .bind(&hash)
    .bind(number)
    .execute(app.db.write())
    .await
    .unwrap();
    assert_eq!(
        listed(&app, &giulia, &id).await.unwrap()["coverArt"],
        id.as_str()
    );
    let response = app
        .get(&format!("/rest/getCoverArt?{giulia}&id={id}&size=64"))
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "image/jpeg");
    app.stop().await;
}

#[tokio::test]
async fn a_playlist_reads_in_xml_and_a_wrong_request_is_refused() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, giulia) = app_of(&app, "giulia", "user").await;
    let made = ok(
        &app,
        &giulia,
        "createPlaylist",
        "name=Xml&songId=tr-2&songId=tr-2",
    )
    .await;
    let id = made["playlist"]["id"].as_str().unwrap().to_owned();
    let xml = app
        .get(&format!("/rest/getPlaylist?{giulia}&id={id}"))
        .await
        .text()
        .await
        .unwrap();
    assert!(
        xml.contains("<playlist ") && xml.contains(&format!(r#" id="{id}" "#)),
        "{xml}"
    );
    assert_eq!(xml.matches("<entry ").count(), 2, "{xml}");
    assert!(xml.contains(r#" id="tr-2" "#), "{xml}");

    for (method, query, error) in [
        ("createPlaylist", "songId=tr-1", 10),
        ("createPlaylist", "name=X&songId=al-1", 70),
        ("updatePlaylist", "name=X", 10),
        ("getPlaylist", "id=al-1", 70),
        ("getPlaylist", "id=pl-999", 70),
        ("deletePlaylist", "id=pl-999", 70),
    ] {
        assert_eq!(
            code(&app, &giulia, method, query).await,
            error,
            "{method} {query}"
        );
    }
    app.stop().await;
}

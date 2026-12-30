//! An access signal upgrades only the album being viewed or heard.
mod common;

use common::{
    TestApp,
    subsonic::{app_of, call},
};
use melodico_core::{
    collection,
    settings::{
        self,
        storage::{Category, Destination},
    },
};
use serde_json::{Value, json};
use std::fs;
use synthlib::format::{self, Tone};

fn old_documents(music: &std::path::Path) -> Value {
    let doc = json!({"format":"melodico","schemaVersion":1,"type":"album",
        "album":{"artists":{"value":["Glass Duo"],"source":"manual"},"title":{"value":"Glass Harbour","source":"manual"},"updatedAt":"2024-06-02T03:04:05Z"}});
    for (name, frequency) in [("First", 300), ("Second", 500)] {
        let dir = music.join(name);
        fs::create_dir_all(&dir).unwrap();
        format::encode(
            format::by_name("flac-16-44").unwrap(),
            Tone {
                frequency,
                seconds: 2,
            },
            &dir.join("01.flac"),
        )
        .unwrap();
        fs::write(dir.join(collection::FILE_NAME), doc.to_string()).unwrap();
    }
    doc
}

async fn now_playing(app: &TestApp, params: &str, ids: &str) {
    let query = format!("{params}&{ids}&submission=false");
    let result = call(app, "scrobble", &query).await;
    assert_eq!(result["status"], "ok");
}

#[tokio::test]
async fn a_page_visit_or_explicit_now_playing_signal_upgrades_only_that_document() {
    let app = TestApp::start().await;
    let music = app.music_dir();
    let (_, client) = app.user("listener", "user").await;
    let (_, params) = app_of(&app, "device", "user").await;
    let doc = old_documents(&music);
    melodico_scanner::scan(&app.db, &app.events, &music)
        .await
        .unwrap();
    let rows = sqlx::query_as::<_, (i64, i64, String)>(
        "SELECT album_id,id,path FROM tracks ORDER BY path",
    )
    .fetch_all(app.db.read())
    .await
    .unwrap();
    let (a, t1, _) = rows[0];
    let (b, t2, _) = rows[1];
    let file = |name: &str| music.join(name).join(collection::FILE_NAME);
    let read = |name: &str| collection::read_album(&fs::read(file(name)).unwrap()).unwrap();
    let open = |album| {
        client
            .post(app.url(&format!("/api/albums/{album}/opened")))
            .header("sec-fetch-site", "same-origin")
            .send()
    };
    assert_eq!(open(a).await.unwrap().status(), 204);
    assert_eq!(read("First"), doc);
    settings::save(
        &app.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    melodico_scanner::scan(&app.db, &app.events, &music)
        .await
        .unwrap();
    assert_eq!(
        client
            .get(app.url(&format!("/api/albums/{a}")))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    for (method, query) in [
        ("getAlbum", format!("id=al-{b}")),
        ("getNowPlaying", String::new()),
        ("scrobble", format!("id=tr-{t1}&id=tr-{t2}&submission=true")),
        ("scrobble", format!("id=tr-{t2}")),
    ] {
        let result = call(&app, method, &format!("{params}&{query}")).await;
        assert_eq!(result["status"], "ok", "{result}");
        assert_eq!(read("First"), doc);
        assert_eq!(read("Second"), doc);
    }
    now_playing(&app, &params, &format!("id=tr-{t1}&id=tr-{t2}")).await;
    let mut upgraded = doc.clone();
    upgraded["schemaVersion"] = Value::from(collection::ALBUM_VERSION);
    assert_eq!(read("Second"), upgraded);
    assert_eq!(read("First"), doc);
    let stamp = fs::metadata(file("Second")).unwrap().modified().unwrap();
    now_playing(&app, &params, &format!("id=tr-{t2}")).await;
    assert_eq!(
        fs::metadata(file("Second")).unwrap().modified().unwrap(),
        stamp
    );
    assert_eq!(read("First"), doc);
    let hidden = music.join("offline");
    fs::rename(music.join("First"), &hidden).unwrap();
    let started = || {
        client
            .post(app.url(&format!("/api/tracks/{t1}/started")))
            .header("sec-fetch-site", "same-origin")
            .send()
    };
    assert_eq!(started().await.unwrap().status(), 204);
    let problems = || melodico_scanner::sync::recovery::failures(&app.db);
    assert_eq!(problems().await.unwrap().len(), 1);
    fs::rename(hidden, music.join("First")).unwrap();
    assert_eq!(read("First"), doc);
    assert_eq!(started().await.unwrap().status(), 204);
    assert_eq!(problems().await.unwrap().len(), 0);
    assert_eq!(read("First"), upgraded);
    // Reintroduce an old file to test two simultaneous page visits separately.
    fs::write(file("First"), doc.to_string()).unwrap();
    melodico_scanner::scan(&app.db, &app.events, &music)
        .await
        .unwrap();
    let (first, second) = tokio::join!(open(a), open(a));
    assert_eq!(first.unwrap().status(), 204);
    assert_eq!(second.unwrap().status(), 204);
    assert_eq!(read("First"), upgraded);
    let stamp = fs::metadata(file("First")).unwrap().modified().unwrap();
    assert_eq!(open(a).await.unwrap().status(), 204);
    assert_eq!(
        fs::metadata(file("First")).unwrap().modified().unwrap(),
        stamp
    );
}

#[tokio::test]
async fn playlist_reads_and_preloading_leave_both_files_untouched_until_playback_starts() {
    use common::http::send_json;
    use reqwest::Method;

    let app = TestApp::start().await;
    let music = app.music_dir();
    let (_, client) = app.user("player", "user").await;
    let mut doc = old_documents(&music);
    settings::save(
        &app.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    let files = ["First", "Second"].map(|name| music.join(name).join(collection::FILE_NAME));
    let bytes = || files.each_ref().map(|file| fs::read(file).unwrap());
    let before = bytes();
    melodico_scanner::scan(&app.db, &app.events, &music)
        .await
        .unwrap();
    let ids = sqlx::query_scalar::<_, i64>("SELECT id FROM tracks ORDER BY path")
        .fetch_all(app.db.read())
        .await
        .unwrap();
    let (status, playlist) = send_json(
        &app,
        &client,
        Method::POST,
        "/api/playlists",
        Some(json!({"name":"Both albums"})),
    )
    .await;
    assert_eq!(status, 201);
    let url = format!("/api/playlists/{}", playlist["id"]);
    let add = format!("{url}/tracks");
    assert_eq!(
        send_json(
            &app,
            &client,
            Method::POST,
            &add,
            Some(json!({"tracks":ids}))
        )
        .await
        .0,
        204
    );
    let (status, page) = send_json(&app, &client, Method::GET, &url, None).await;
    assert_eq!(status, 200);
    let entries = page["tracks"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for (entry, id) in entries.iter().zip(&ids) {
        assert_eq!(entry["track_id"], *id);
    }
    let (status, results) =
        send_json(&app, &client, Method::GET, "/api/search?q=Glass", None).await;
    assert_eq!(status, 200);
    let albums = results["albums"].as_array().unwrap();
    assert_eq!(albums.len(), 2);
    assert!(albums.iter().all(|album| album["title"] == "Glass Harbour"));
    for track in &ids {
        let response = client
            .get(app.url(&format!("/api/tracks/{track}/stream")))
            .header("range", "bytes=0-63")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 206);
        assert_eq!(response.bytes().await.unwrap().len(), 64);
    }
    assert_eq!(bytes(), before);
    doc["schemaVersion"] = Value::from(collection::ALBUM_VERSION);
    for (i, id) in ids.iter().enumerate() {
        let route = format!("/api/tracks/{id}/started");
        assert_eq!(
            send_json(&app, &client, Method::POST, &route, None).await.0,
            204
        );
        let after = bytes();
        assert_eq!(collection::read_album(&after[i]).unwrap(), doc);
        if i == 0 {
            assert_eq!(after[1], before[1]);
        }
    }
}

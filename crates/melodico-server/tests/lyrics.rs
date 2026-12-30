//! Test only synthetic file tags, local sidecars and a fake metadata service.
#[path = "lyrics/batch.rs"]
mod batch;
mod common;
#[path = "lyrics/recheck.rs"]
mod recheck;
#[path = "lyrics/replacement.rs"]
mod replacement;
#[path = "lyrics/review.rs"]
mod review;
#[path = "lyrics/switch.rs"]
mod switch;

use common::{Launch, TestApp, library};
use melodico_core::settings;
use reqwest::Client;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SONG: &str = "/api/tracks/1/lyrics";
const AUDIO: &str = "Synthetic/Collection/01 Test.flac";

async fn setup(server: &MockServer, mirror: Option<PathBuf>) -> (TestApp, i64, Client) {
    let app = TestApp::launch(Launch {
        lrclib: format!("{}/api/get", server.uri()).parse().unwrap(),
        lyrics_dir: mirror,
        ..Launch::default()
    })
    .await;
    library::load(&app.db).await;
    let audio = app.music_dir().join(AUDIO);
    fs::create_dir_all(audio.parent().unwrap()).unwrap();
    fs::write(&audio, b"synthetic").unwrap();
    sqlx::query("UPDATE tracks SET path=?,file_tags=? WHERE id=1")
        .bind(AUDIO)
        .bind(json!({"title":"Test","artists":["Original"],"album":"Collection"}).to_string())
        .execute(app.db.write())
        .await
        .unwrap();
    let (id, client) = app.user("ada", "listener").await;
    (app, id, client)
}

async fn configure(app: &TestApp, mode: &str, storage: &str) {
    settings::save(
        &app.db,
        &[
            ("lyrics.mode", json!(mode).to_string()),
            ("storage.music.lyrics", json!(storage).to_string()),
        ],
    )
    .await
    .unwrap();
}

async fn request(app: &TestApp, client: &Client, method: &str) -> Value {
    let req = match method {
        "read" => client.get(app.url(SONG)),
        "play" => client.post(app.url(&format!("{SONG}?trigger=play"))),
        _ => client.post(app.url(SONG)),
    };
    let answer = req
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 200);
    answer.json().await.unwrap()
}

async fn expect_one(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path("/api/get"))
        .and(query_param("artist_name", "Original"))
        .and(query_param("track_name", "Test"))
        .and(query_param("album_name", "Collection"))
        .and(query_param("duration", "540"))
        .respond_with(response)
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn first_play_looks_up_missing_lyrics_once_without_writing_to_the_album() {
    let server = MockServer::start().await;
    let (app, _, client) = setup(&server, None).await;
    let local = request(&app, &client, "read").await;
    assert_eq!(local["mode"], "automatic");
    assert_eq!(local["can_fetch"], true);
    assert!(server.received_requests().await.unwrap().is_empty());
    expect_one(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false, "plainLyrics":"Synthetic test"
        })),
    )
    .await;
    let fetched = request(&app, &client, "play").await;
    assert_eq!(fetched["status"], "found");
    assert_eq!(fetched["source"], "lrclib");
    assert_eq!(request(&app, &client, "play").await, fetched);
    assert_eq!(request(&app, &client, "read").await, fetched);
    assert!(!app.music_dir().join(AUDIO).with_extension("txt").exists());
    app.stop().await;
}

#[tokio::test]
async fn offline_access_and_music_permission_apply_to_both_apis() {
    let server = MockServer::start().await;
    let (app, id, client) = setup(&server, None).await;
    let (_, key) = app.app_key(&client).await;
    let rest = format!("/rest/getLyricsBySongId.view?v=1.16.1&c=test&apiKey={key}&id=tr-1");
    configure(&app, "off", "data").await;
    assert_eq!(request(&app, &client, "fetch").await["mode"], "off");
    configure(&app, "on_demand", "album").await;
    assert_eq!(request(&app, &client, "play").await["status"], "missing");
    assert_eq!(request(&app, &client, "read").await["can_fetch"], true);
    let response: Value = app
        .get(&format!("{rest}&f=json"))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(
        response["subsonic-response"]["lyricsList"]["structuredLyrics"],
        json!([])
    );
    let path = app.music_dir().join(AUDIO);
    fs::write(path.with_extension("txt"), "one & two").unwrap();
    assert_eq!(request(&app, &client, "fetch").await["source"], "album");
    fs::write(path.with_extension("lrc"), "[00:02.30]one & two").unwrap();
    let xml = app.get(&rest).await.text().await.unwrap();
    assert!(
        xml.contains(r#"<line start="2300">one &amp; two</line>"#),
        "{xml}"
    );
    let response: Value = app
        .get(&format!("{rest}&f=json"))
        .await
        .json()
        .await
        .unwrap();
    let lyrics = &response["subsonic-response"]["lyricsList"]["structuredLyrics"][0];
    assert_eq!(lyrics["synced"], true);
    assert_eq!(lyrics["line"][0]["start"], 2300);
    assert_eq!(
        client
            .get(app.url("/api/tracks/4/lyrics"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    sqlx::query("UPDATE users SET lib_music=0 WHERE id=?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(
        client.get(app.url(SONG)).send().await.unwrap().status(),
        403
    );
    assert_eq!(
        client
            .post(app.url(SONG))
            .header("sec-fetch-site", "same-origin")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let response: Value = app
        .get(&format!("{rest}&f=json"))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(response["subsonic-response"]["error"]["code"], 50);
    assert!(server.received_requests().await.unwrap().is_empty());
    app.stop().await;
}

#[tokio::test]
async fn concurrent_listeners_share_a_lookup_and_local_edits_take_priority() {
    let server = MockServer::start().await;
    let (app, _, client) = setup(&server, None).await;
    configure(&app, "automatic", "album").await;
    expect_one(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false,"syncedLyrics":"[00:02.00]example","plainLyrics":"plain"
        })),
    )
    .await;
    let (a, b) = tokio::join!(
        request(&app, &client, "play"),
        request(&app, &client, "play")
    );
    assert_eq!(a, b);
    assert_eq!(a["source"], "lrclib");
    assert_eq!(a["lines"], json!([{"start":2000,"value":"example"}]));
    let path = app.music_dir().join(AUDIO).with_extension("lrc");
    assert!(path.exists());
    fs::write(&path, "[00:01]edited").unwrap();
    let edited = request(&app, &client, "fetch").await;
    assert_eq!(edited["source"], "album");
    assert_eq!(edited["lines"][0]["value"], "edited");
    fs::remove_file(path).unwrap();
    configure(&app, "off", "data").await;
    assert_eq!(request(&app, &client, "read").await["source"], "lrclib");
    sqlx::query("UPDATE tracks SET fingerprint='changed' WHERE id=1")
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(request(&app, &client, "read").await["status"], "missing");
    app.stop().await;
}

#[tokio::test]
async fn the_legacy_mirror_is_read_even_with_database_storage_and_never_written() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(AUDIO).with_extension("txt");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "local").unwrap();
    let server = MockServer::start().await;
    let (app, _, client) = setup(&server, Some(root.path().to_owned())).await;
    configure(&app, "on_demand", "data").await;
    let answer = request(&app, &client, "fetch").await;
    assert_eq!(answer["source"], "external");
    assert_eq!(fs::read_to_string(&path).unwrap(), "local");
    fs::rename(&path, path.with_extension("old")).unwrap();
    expect_one(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false, "plainLyrics":"sample"
        })),
    )
    .await;
    let response = request(&app, &client, "fetch").await;
    assert_eq!(response["lines"][0], json!({"value":"sample","start":null}));
    assert_eq!(request(&app, &client, "fetch").await, response);
    assert!(!path.exists());
    assert!(!app.music_dir().join(AUDIO).with_extension("txt").exists());
    app.stop().await;
}

#[tokio::test]
async fn a_blocked_album_destination_falls_back_to_the_database() {
    let server = MockServer::start().await;
    let (app, _, client) = setup(&server, None).await;
    let path = app.music_dir().join(AUDIO).with_extension("txt");
    fs::create_dir(&path).unwrap();
    configure(&app, "on_demand", "album").await;
    expect_one(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false, "plainLyrics":"sample"
        })),
    )
    .await;
    let response = request(&app, &client, "fetch").await;
    assert_eq!(response["status"], "found");
    assert_eq!(request(&app, &client, "read").await, response);
    assert!(path.is_dir());
    app.stop().await;
}

#[tokio::test]
async fn misses_and_instrumentals_are_cached_but_transient_errors_are_not() {
    for (response, status) in [
        (ResponseTemplate::new(404), "missing"),
        (
            ResponseTemplate::new(200).set_body_json(json!({"instrumental":true})),
            "instrumental",
        ),
        (ResponseTemplate::new(502), "unavailable"),
    ] {
        let server = MockServer::start().await;
        let (app, _, client) = setup(&server, None).await;
        configure(&app, "on_demand", "data").await;
        expect_one(&server, response).await;
        let answer = request(&app, &client, "fetch").await;
        assert_eq!(answer["status"], status);
        if status == "unavailable" {
            assert_eq!(request(&app, &client, "read").await["can_fetch"], true);
        } else {
            assert_eq!(answer["can_fetch"], false);
            assert_eq!(request(&app, &client, "fetch").await, answer);
        }
        if status == "missing" {
            let days: i64 =
                sqlx::query_scalar("SELECT (retry_at-unixepoch()+60)/86400 FROM track_lyrics")
                    .fetch_one(app.db.read())
                    .await
                    .unwrap();
            assert_eq!(days, 30);
            sqlx::query("UPDATE track_lyrics SET retry_at=0")
                .execute(app.db.write())
                .await
                .unwrap();
            assert_eq!(request(&app, &client, "read").await["can_fetch"], true);
        }
        app.stop().await;
    }
}

#[tokio::test]
async fn replacing_a_mirror_ancestor_with_a_link_never_enables_album_writes() {
    let root = tempfile::tempdir().unwrap();
    let parent = root.path().join("parent");
    let mirror = parent.join("mirror");
    fs::create_dir_all(&mirror).unwrap();
    let server = MockServer::start().await;
    let (app, _, client) = setup(&server, Some(mirror)).await;
    configure(&app, "automatic", "data").await;
    fs::rename(&parent, root.path().join("original")).unwrap();
    let redirected = root.path().join("redirected");
    fs::create_dir_all(redirected.join("mirror")).unwrap();
    std::os::unix::fs::symlink(&redirected, parent).unwrap();
    let file = redirected.join("mirror").join(AUDIO).with_extension("txt");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "unexpected").unwrap();
    assert_eq!(request(&app, &client, "read").await["status"], "missing");
    fs::remove_file(&file).unwrap();
    expect_one(
        &server,
        ResponseTemplate::new(200)
            .set_body_json(json!({"instrumental":false, "plainLyrics":"sample"})),
    )
    .await;
    let result = request(&app, &client, "play").await;
    assert_eq!(result["status"], "found");
    assert_eq!(request(&app, &client, "read").await, result);
    assert!(!file.exists());
    assert!(!app.music_dir().join(AUDIO).with_extension("txt").exists());
    app.stop().await;
}

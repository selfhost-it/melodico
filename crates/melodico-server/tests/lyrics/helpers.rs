use crate::common::{Launch, TestApp, library};
use melodico_core::settings;
use reqwest::Client;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub(super) const SONG: &str = "/api/tracks/1/lyrics";
pub(super) const AUDIO: &str = "Synthetic/Collection/01 Test.flac";

pub(super) async fn setup(server: &MockServer, mirror: Option<PathBuf>) -> (TestApp, i64, Client) {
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

pub(super) async fn configure(app: &TestApp, mode: &str, storage: &str) {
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

pub(super) async fn request(app: &TestApp, client: &Client, method: &str) -> Value {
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

pub(super) async fn expect_one(server: &MockServer, response: ResponseTemplate) {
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

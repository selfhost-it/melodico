//! The check of the setup code before the first admin: `POST /api/setup/check`.

mod common;

use std::time::{Duration, Instant};

use common::TestApp;
use melodico_server::Site;
use melodico_server::setup::Setup;
use serde_json::{Value, json};

const CODE: &str = "ABCD-EFGH";
const WRONG: &str = "ABCD-EFGJ";

async fn waiting() -> TestApp {
    TestApp::start_full(Site::default(), Setup::with_code(CODE)).await
}

async fn post(app: &TestApp, path: &str, body: Value) -> reqwest::Response {
    app.client
        .post(app.url(path))
        .header("sec-fetch-site", "same-origin")
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn check(app: &TestApp, code: &str) -> reqwest::Response {
    post(app, "/api/setup/check", json!({ "code": code })).await
}

async fn error_code(response: reqwest::Response) -> (u16, String) {
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap();
    let code = body["error"]["code"].as_str().unwrap_or_default();
    (status, code.to_owned())
}

#[tokio::test]
async fn the_right_code_shows_the_folders_and_stays_for_the_setup() {
    let app = waiting().await;
    std::fs::write(app.music_dir().join("01.flac"), b"").unwrap();
    let checked = check(&app, "abcd efgh").await;
    assert_eq!(checked.status(), 200);
    let folders: Value = checked.json().await.unwrap();
    let music = app.music_dir().display().to_string();
    assert_eq!(
        folders,
        json!({
            "music_dir": { "path": music, "state": "readable" },
            "audiobooks_dir": null,
        })
    );
    // The check does not end the code: the same code creates the admin.
    let body = json!({ "code": CODE, "username": "giulia", "password": "correct horse battery" });
    assert_eq!(post(&app, "/api/setup", body).await.status(), 200);
    let after = check(&app, CODE).await;
    assert_eq!(error_code(after).await, (409, "setup_done".to_owned()));
    app.stop().await;
}

#[tokio::test]
async fn a_music_folder_that_is_not_there_is_not_found() {
    let app = waiting().await;
    std::fs::remove_dir(app.music_dir()).unwrap();
    let folders: Value = check(&app, CODE).await.json().await.unwrap();
    assert_eq!(folders["music_dir"]["state"], "not_found");
    app.stop().await;
}

#[tokio::test]
async fn an_empty_music_folder_is_empty() {
    // A share not mounted, or a Docker volume on a folder that Docker created.
    let app = waiting().await;
    let folders: Value = check(&app, CODE).await.json().await.unwrap();
    assert_eq!(folders["music_dir"]["state"], "empty");
    app.stop().await;
}

#[tokio::test]
async fn without_a_code_the_check_is_done() {
    let app = TestApp::start().await;
    let refused = check(&app, CODE).await;
    assert_eq!(error_code(refused).await, (409, "setup_done".to_owned()));
    app.stop().await;
}

#[tokio::test]
async fn wrong_codes_share_the_limits_of_the_setup() {
    let app = waiting().await;
    for _ in 0..5 {
        let wrong = check(&app, WRONG).await;
        assert_eq!(
            error_code(wrong).await,
            (401, "invalid_setup_code".to_owned())
        );
    }
    // The sixth failure on the code waits, whichever request makes it.
    let start = Instant::now();
    let body = json!({ "code": WRONG, "username": "giulia", "password": "correct horse battery" });
    let wrong = post(&app, "/api/setup", body).await;
    assert_eq!(
        error_code(wrong).await,
        (401, "invalid_setup_code".to_owned())
    );
    assert!(
        start.elapsed() >= Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
    // The right code clears the failures: the next wrong one does not wait.
    assert_eq!(check(&app, CODE).await.status(), 200);
    let start = Instant::now();
    let wrong = check(&app, WRONG).await;
    assert_eq!(
        error_code(wrong).await,
        (401, "invalid_setup_code".to_owned())
    );
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
    app.stop().await;
}

//! The scan of the library through the API: start, stop, status, and who may.

mod common;

use std::time::{Duration, Instant};

use common::TestApp;
use common::library::{load, write_files};
use reqwest::Method;
use serde_json::{Value, json};

async fn send(app: &TestApp, client: &reqwest::Client, method: Method) -> reqwest::Response {
    client
        .request(method, app.url("/api/library/scan"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn starting_or_stopping_a_scan_needs_the_permission() {
    let app = TestApp::start().await;
    for method in [Method::GET, Method::POST, Method::DELETE] {
        let anonymous = send(&app, &app.client, method.clone()).await;
        assert_eq!(anonymous.status(), 401, "{method}");
    }
    let (_, user) = app.user("listener-of-scans", "user").await;
    for method in [Method::POST, Method::DELETE] {
        let refused = send(&app, &user, method.clone()).await;
        assert_eq!(refused.status(), 403, "{method}");
        let error: Value = refused.json().await.unwrap();
        assert_eq!(error["error"]["code"], "forbidden_permission");
    }
    let status: Value = send(&app, &user, Method::GET).await.json().await.unwrap();
    assert_eq!(status, serde_json::json!({"running": null, "last": null}));
    app.stop().await;
}

#[tokio::test]
async fn an_admin_starts_a_scan_and_sees_how_it_ended() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin-of-scans", "admin").await;
    let started = send(&app, &admin, Method::POST).await;
    assert_eq!(started.status(), 202);
    let id = started.json::<Value>().await.unwrap()["job_id"].clone();
    // The music folder of the test app does not exist: the scan stops, and says why.
    let begin = Instant::now();
    let last = loop {
        let status: Value = send(&app, &admin, Method::GET).await.json().await.unwrap();
        if status["running"].is_null() && status["last"]["id"] == id {
            break status["last"].clone();
        }
        assert!(begin.elapsed() < Duration::from_secs(10), "{status}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(last["state"], "failed");
    assert_eq!(last["partial"], false);
    assert!(
        last["error"].as_str().unwrap().contains("not mounted"),
        "{last}"
    );
    let stopped = send(&app, &admin, Method::DELETE).await;
    assert_eq!(stopped.status(), 404, "no scan runs");
    app.stop().await;
}

#[tokio::test]
async fn a_scan_of_one_folder_leaves_the_others_as_they_are() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let music = app.music_dir();
    write_files(&music);
    // Sinnerman is gone from the disk: a scan of the whole music folder would see it.
    std::fs::remove_dir_all(music.join("Nina Simone")).unwrap();
    let (_, admin) = app.user("admin-of-folders", "admin").await;
    let post = |folder: &'static str| {
        admin
            .post(app.url("/api/library/scan"))
            .header("sec-fetch-site", "same-origin")
            .json(&json!({ "folder": folder }))
            .send()
    };
    for (folder, status, code) in [
        ("../outside", 400, "invalid_path"),
        ("Nobody", 404, "not_found"),
    ] {
        let refused = post(folder).await.unwrap();
        assert_eq!(refused.status(), status, "{folder}");
        let error: Value = refused.json().await.unwrap();
        assert_eq!(error["error"]["code"], code, "{folder}");
    }
    let started = post("Miles Davis/").await.unwrap();
    assert_eq!(started.status(), 202);
    let id = started.json::<Value>().await.unwrap()["job_id"].clone();
    let begin = Instant::now();
    loop {
        let status: Value = send(&app, &admin, Method::GET).await.json().await.unwrap();
        if status["running"].is_null() && status["last"]["id"] == id {
            assert_eq!(status["last"]["partial"], true, "{status}");
            break;
        }
        assert!(begin.elapsed() < Duration::from_secs(10), "{status}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let missing: Option<i64> = sqlx::query_scalar("SELECT missing_since FROM tracks WHERE id = 3")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(missing, None, "Sinnerman is out of the scan");
    app.stop().await;
}

#[tokio::test]
async fn tracks_include_every_replay_gain_key_even_without_tags() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, user) = app.user("listener-of-tracks", "user").await;
    let page: Value = user
        .get(app.url("/api/tracks"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    for track in items {
        assert_eq!(
            track["replay_gain"],
            json!({
                "track_gain": null, "track_peak": null, "album_gain": null, "album_peak": null
            })
        );
    }
    app.stop().await;
}

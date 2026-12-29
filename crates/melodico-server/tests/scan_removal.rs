//! An admin confirms the removal described by the last full scan, once and for one root only.

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use common::http::send_json as send;
use common::{Launch, TestApp};
use reqwest::{Client, Method};
use serde_json::{Value, json};
use synthlib::format::{self, Tone};

const SCAN: &str = "/api/library/scan";
const MUSIC: &str = "/api/admin/library/confirm-removal";
const BOOKS: &str = "/api/admin/audiobooks/confirm-removal";

fn files(root: &Path) {
    for n in 1..=5 {
        let folder = root.join(if n <= 2 { "Gone" } else { "Kept" });
        fs::create_dir_all(&folder).unwrap();
        let tone = Tone {
            frequency: 300 + 50 * n,
            seconds: 1,
        };
        let file = folder.join(format!("{n}.flac"));
        format::encode(format::by_name("flac-16-44").unwrap(), tone, &file).unwrap();
    }
}

async fn run(app: &TestApp, admin: &Client, path: &str, body: Value) -> Value {
    let (status, started) = send(app, admin, Method::POST, path, Some(body)).await;
    assert_eq!(status, 202, "{started}");
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let (_, state) = send(app, admin, Method::GET, SCAN, None).await;
            if state["running"].is_null() && state["last"]["id"] == started["job_id"] {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap()
}

async fn tracks(app: &TestApp) -> Vec<(i64, bool)> {
    sqlx::query_as("SELECT id, missing_since IS NOT NULL FROM tracks ORDER BY path")
        .fetch_all(app.db.read())
        .await
        .unwrap()
}

fn refusal() -> Value {
    json!({"reason": "too_many_missing", "missing": 2, "known": 5})
}

#[tokio::test]
async fn a_successful_partial_scan_keeps_the_full_refusal_until_one_confirmed_scan() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    files(&root);
    run(&app, &admin, SCAN, json!({})).await;
    let before = tracks(&app).await;
    assert_eq!(before.len(), 5);
    let away = app.data_dir().join("away");
    fs::rename(root.join("Gone"), &away).unwrap();
    let stopped = run(&app, &admin, SCAN, json!({})).await;
    assert_eq!(stopped["last"]["state"], "failed");
    let partial = run(&app, &admin, SCAN, json!({"folder": "Kept"})).await;
    assert_eq!(partial["last"]["state"], "done");
    assert_eq!(partial["last"]["partial"], true);
    assert_eq!(tracks(&app).await, before);
    let full = &partial["last_full"];
    assert_eq!(full, &stopped["last"]);
    assert!(full["finished_at"].is_number());
    assert_eq!(full["music_refusal"], refusal());
    assert_eq!(partial["missing_days"], 365);
    sqlx::query("INSERT INTO settings (key, value) VALUES ('scan.missing_days', '30')")
        .execute(app.db.write())
        .await
        .unwrap();
    let (_, current) = send(&app, &admin, Method::GET, SCAN, None).await;
    assert_eq!(current["missing_days"], 30);

    let body = json!({"job_id": full["id"], "missing_days": 30});
    let (_, user) = app.user("bruno", "user").await;
    let (_, public) = send(&app, &user, Method::GET, SCAN, None).await;
    assert!(public["last_full"].is_null() && public["missing_days"].is_null());
    let forbidden = send(&app, &user, Method::POST, MUSIC, Some(body.clone())).await;
    assert_eq!(forbidden.0, 403);
    let confirmed = run(&app, &admin, MUSIC, body.clone()).await;
    assert_eq!(confirmed["last_full"], confirmed["last"]);
    assert_eq!(confirmed["last_full"]["state"], "done");
    assert_eq!(confirmed["last_full"]["counters"]["tracks_removed"], 2);
    let during = tracks(&app).await;
    assert_eq!(during.len(), 5);
    assert_eq!(during.iter().filter(|(_, missing)| *missing).count(), 2);
    let stale = send(&app, &admin, Method::POST, MUSIC, Some(body)).await;
    assert_eq!(stale.0, 409);

    fs::rename(&away, root.join("Gone")).unwrap();
    run(&app, &admin, SCAN, json!({})).await;
    assert_eq!(tracks(&app).await, before);
    fs::rename(root.join("Gone"), &away).unwrap();
    let stopped = run(&app, &admin, SCAN, json!({})).await;
    assert_eq!(stopped["last_full"]["music_refusal"], refusal());
    assert_eq!(tracks(&app).await, before);
    app.stop().await;
}

#[tokio::test]
async fn confirming_audiobook_files_does_not_confirm_music_or_a_later_loss() {
    let app = TestApp::launch(Launch {
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    let (_, admin) = app.user("ada", "admin").await;
    let (_, user) = app.user("bruno", "listener").await;
    let music = app.music_dir();
    let books = app.state.audiobooks_dir.clone().unwrap();
    files(&music);
    files(&books);
    run(&app, &admin, SCAN, json!({})).await;
    let present = || {
        sqlx::query_scalar::<_, i64>(
            "SELECT id FROM audiobooks WHERE missing_since IS NULL ORDER BY id",
        )
        .fetch_all(app.db.read())
    };
    let ids = present().await.unwrap();
    assert_eq!(ids.len(), 2);
    let before = tracks(&app).await;
    let away = app.data_dir().join("away");
    fs::rename(books.join("Gone"), &away).unwrap();
    fs::remove_dir_all(music.join("Gone")).unwrap();
    let stopped = run(&app, &admin, SCAN, json!({})).await;
    let full = &stopped["last_full"];
    assert_eq!(full["music_refusal"], refusal());
    assert_eq!(full["audiobooks_refusal"], refusal());
    let body = json!({"job_id": full["id"]});
    let (_, public) = send(&app, &user, Method::GET, SCAN, None).await;
    assert!(public["last"]["error"].is_null());
    assert!(public["last"]["music_refusal"].is_null());
    assert!(public["last"]["audiobooks_refusal"].is_null());
    let forbidden = send(&app, &user, Method::POST, BOOKS, Some(body.clone())).await;
    assert_eq!(forbidden.0, 403);
    assert_eq!(present().await.unwrap(), ids);

    let confirmed = run(&app, &admin, BOOKS, body).await;
    assert!(confirmed["last_full"]["audiobooks_refusal"].is_null());
    assert_eq!(confirmed["last_full"]["music_refusal"], refusal());
    assert_eq!(tracks(&app).await, before);
    assert_eq!(present().await.unwrap().len(), 1);
    fs::rename(&away, books.join("Gone")).unwrap();
    run(&app, &admin, SCAN, json!({})).await;
    assert_eq!(present().await.unwrap(), ids);
    fs::rename(books.join("Gone"), &away).unwrap();
    let stopped = run(&app, &admin, SCAN, json!({})).await;
    assert_eq!(stopped["last_full"]["audiobooks_refusal"], refusal());
    assert_eq!(present().await.unwrap(), ids);
    app.stop().await;
}

#[tokio::test]
async fn busy_or_changed_removal_never_arms_a_later_scan() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    files(&root);
    run(&app, &admin, SCAN, json!({})).await;
    let before = tracks(&app).await;
    fs::remove_dir_all(root.join("Gone")).unwrap();
    let stopped = run(&app, &admin, SCAN, json!({})).await;
    let body = json!({"job_id": stopped["last_full"]["id"], "missing_days": 365});

    sqlx::query(
        "INSERT INTO jobs (kind, state, triggered_by) VALUES ('scan', 'running', 'watcher')",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let (_, status) = send(&app, &admin, Method::GET, SCAN, None).await;
    assert_eq!(status["running"]["partial"], true);
    assert_eq!(status["last_full"], stopped["last_full"]);
    let busy = send(&app, &admin, Method::POST, MUSIC, Some(body.clone())).await;
    assert_eq!(busy.0, 409);
    assert_eq!(busy.1["error"]["code"], "job_running");
    sqlx::query("UPDATE jobs SET state = 'cancelled' WHERE state = 'running'")
        .execute(app.db.write())
        .await
        .unwrap();
    let malformed = send(&app, &admin, Method::POST, MUSIC, Some(json!({}))).await;
    assert_eq!(malformed.0, 400);

    // Between the dialog and the new walk the rest of the disk went away as well.
    fs::remove_dir_all(root.join("Kept")).unwrap();
    let changed = run(&app, &admin, MUSIC, body).await;
    let empty = json!({"reason": "empty", "missing": 5, "known": 5});
    assert_eq!(changed["last_full"]["music_refusal"], empty);
    let next = run(&app, &admin, SCAN, json!({})).await;
    assert_eq!(next["last_full"]["music_refusal"], empty);
    assert_eq!(tracks(&app).await, before);
    let body = json!({"job_id": next["last_full"]["id"], "missing_days": 365});
    let confirmed = run(&app, &admin, MUSIC, body).await;
    assert_eq!(confirmed["last_full"]["counters"]["tracks_removed"], 5);
    app.stop().await;
}

#[tokio::test]
async fn changing_the_recovery_period_invalidates_an_open_dialog() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    files(&root);
    run(&app, &admin, SCAN, json!({})).await;
    let before = tracks(&app).await;
    fs::remove_dir_all(root.join("Gone")).unwrap();
    let stopped = run(&app, &admin, SCAN, json!({})).await;
    let body = json!({"job_id": stopped["last_full"]["id"], "missing_days": 365});
    sqlx::query("INSERT INTO settings (key, value) VALUES ('scan.missing_days', '0')")
        .execute(app.db.write())
        .await
        .unwrap();
    let stale = send(&app, &admin, Method::POST, MUSIC, Some(body)).await;
    assert_eq!(stale.0, 409);
    assert_eq!(tracks(&app).await, before);
    app.stop().await;
}

#[tokio::test]
async fn a_partial_refusal_can_start_one_full_scan_for_the_same_loss() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    files(&root);
    let initial = run(&app, &admin, SCAN, json!({})).await;
    for n in 1..=2 {
        fs::remove_file(root.join(format!("Gone/{n}.flac"))).unwrap();
    }
    let partial = run(&app, &admin, SCAN, json!({"folder": "Gone"})).await;
    assert_eq!(partial["last_full"], initial["last"]);
    assert_eq!(partial["last"]["music_refusal"], refusal());
    let later = run(&app, &admin, SCAN, json!({"folder": "Kept"})).await;
    assert_eq!(later["last"]["state"], "done");
    assert_eq!(later["last_full"], initial["last"]);
    assert_eq!(later["partial_refusals"][0], partial["last"]);
    let (_, user) = app.user("bruno", "user").await;
    let (_, public) = send(&app, &user, Method::GET, SCAN, None).await;
    assert!(public["partial_refusals"].is_null());
    let body = json!({"job_id": partial["last"]["id"], "missing_days": 365});
    let confirmed = run(&app, &admin, MUSIC, body).await;
    assert_eq!(confirmed["last_full"], confirmed["last"]);
    assert_eq!(confirmed["last_full"]["counters"]["tracks_removed"], 2);
    assert!(confirmed["partial_refusals"].is_null());
    app.stop().await;
}

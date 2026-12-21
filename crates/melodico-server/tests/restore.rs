//! Restores from server snapshots, including the actual exit and next start of the binary.

mod common;
mod serve;

use std::fs;
use std::time::{Duration, Instant};

use common::TestApp;
use melodico_core::backup;
use reqwest::{Client, Response};
use serde_json::{Value, json};
use serve::Server;

const NAME: &str = "melodico-20200101-0300.db";

async fn post(client: &Client, base: &str, path: &str, body: Value) -> Response {
    client
        .post(format!("{base}/api/{path}"))
        .header("sec-fetch-site", "same-origin")
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn restore(client: &Client, base: &str, name: &str) -> Response {
    post(client, base, "admin/restore", json!({"file": name})).await
}

async fn get(client: &Client, base: &str, path: &str) -> Value {
    client
        .get(format!("{base}/api/{path}"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn server_info(client: &Client, base: &str) -> Value {
    get(client, base, "server/info").await["admin"].take()
}

async fn pause(start: Instant) {
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "timeout waiting for the server"
    );
    tokio::time::sleep(Duration::from_millis(40)).await;
}

#[tokio::test]
async fn only_admins_can_name_a_completed_local_backup() {
    let app = TestApp::start().await;
    let (_, user) = app.user("listener", "user").await;
    let (_, admin) = app.user("admin", "admin").await;
    assert_eq!(restore(&user, &app.base, NAME).await.status(), 403);
    for name in [
        "../melodico.db",
        "/tmp/melodico-20200101-0300.db",
        "melodico-20200101-0300.db.part",
        "pre-migration-1.db",
    ] {
        let response = restore(&admin, &app.base, name).await;
        assert_eq!(response.status(), 422);
        assert_eq!(
            response.json::<Value>().await.unwrap()["error"]["code"],
            "invalid_request"
        );
    }
    assert_eq!(restore(&admin, &app.base, NAME).await.status(), 404);
    let backups = app.data_dir().join("backups");
    fs::create_dir_all(&backups).unwrap();
    std::os::unix::fs::symlink(app.data_dir().join("melodico.db"), backups.join(NAME)).unwrap();
    assert_eq!(restore(&admin, &app.base, NAME).await.status(), 404);
    app.stop().await;
}

async fn wait_for_job(db: &sqlx::SqlitePool, response: Response) -> String {
    assert_eq!(response.status(), 202);
    let id = response.json::<Value>().await.unwrap()["job_id"]
        .as_i64()
        .unwrap();
    let start = Instant::now();
    loop {
        let state: String = sqlx::query_scalar("SELECT state FROM jobs WHERE id = ?")
            .bind(id)
            .fetch_one(db)
            .await
            .unwrap();
        if state != "running" {
            return state;
        }
        pause(start).await;
    }
}

#[tokio::test]
async fn only_admins_can_recover_the_requested_restore_after_missing_its_event() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    let (_, user) = app.user("listener", "user").await;
    sqlx::query(
        "INSERT INTO jobs (id, kind, state, error, triggered_by) VALUES
         (41, 'restore', 'failed', 'cannot validate the backup', 'user:1'),
         (42, 'restore', 'cancelled', NULL, 'user:1'),
         (43, 'backup', 'failed', 'another error', 'schedule')",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let path = "server/info?restore_job_id=41";
    assert!(get(&user, &app.base, path).await["admin"].is_null());
    assert!(
        server_info(&admin, &app.base)
            .await
            .get("restore_job")
            .is_none()
    );
    assert_eq!(
        get(&admin, &app.base, path).await["admin"]["restore_job"],
        json!({"id": 41, "state": "failed", "error": "cannot validate the backup"})
    );
    let cancelled = get(&admin, &app.base, "server/info?restore_job_id=42").await;
    assert_eq!(
        cancelled["admin"]["restore_job"],
        json!({"id": 42, "state": "cancelled", "error": null})
    );
    let other = get(&admin, &app.base, "server/info?restore_job_id=43").await;
    assert!(other["admin"].get("restore_job").is_none());
    app.stop().await;
}

#[tokio::test]
async fn damaged_or_empty_snapshots_do_not_stop_the_server() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    let backups = app.data_dir().join("backups");
    fs::create_dir_all(&backups).unwrap();
    for bytes in ["invalid database", ""] {
        fs::write(backups.join(NAME), bytes).unwrap();
        let response = restore(&admin, &app.base, NAME).await;
        assert_eq!(wait_for_job(app.db.read(), response).await, "failed");
        assert!(!app.state.stopping.is_cancelled());
        assert!(!app.data_dir().join(format!("restore-{NAME}")).exists());
        assert!(!app.data_dir().join(format!("restore-{NAME}.part")).exists());
        assert!(server_info(&admin, &app.base).await["restored_from"].is_null());
    }
    app.stop().await;
}

#[tokio::test]
async fn restore_keeps_a_private_copy_before_rotating() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    let backups = app.data_dir().join("backups");
    let response = post(&admin, &app.base, "admin/backup", Value::Null).await;
    assert_eq!(wait_for_job(app.db.read(), response).await, "done");
    let file = backup::snapshots(&backups).unwrap().pop().unwrap().file;
    fs::rename(backups.join(file), backups.join(NAME)).unwrap();
    let chosen = fs::read(backups.join(NAME)).unwrap();
    sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('backup.keep', '1')")
        .execute(app.db.write())
        .await
        .unwrap();
    let response = restore(&admin, &app.base, NAME).await;
    assert_eq!(response.status(), 202);
    assert_eq!(wait_for_job(app.db.read(), response).await, "done");
    assert!(app.state.stopping.is_cancelled());
    assert_eq!(
        fs::read(app.data_dir().join(format!("restore-{NAME}"))).unwrap(),
        chosen
    );
    assert_eq!(backup::snapshots(&backups).unwrap().len(), 1);
    assert!(!backups.join(NAME).exists());
    app.stop().await;
}

#[tokio::test]
async fn a_second_restore_and_a_concurrent_backup_are_refused() {
    use axum::{body::Body, http::Request};
    use melodico_core::jobs::{JobFn, Jobs, Trigger};
    use std::sync::Arc;
    use tower::ServiceExt;

    let app = TestApp::in_process(common::Launch::default()).await;
    let (id, _) = app.user("admin", "admin").await;
    let cookie = app.cookie(id, None, None).await;
    let backups = app.data_dir().join("backups");
    fs::create_dir_all(&backups).unwrap();
    fs::write(backups.join(NAME), "fixture").unwrap();
    let wait: JobFn = Arc::new(|job| {
        Box::pin(async move {
            job.cancelled().await;
            Ok(())
        })
    });
    let mut state = app.state.clone();
    let jobs = Jobs::new(
        app.db.clone(),
        app.events.clone(),
        [("restore", wait.clone()), ("backup", wait)],
    )
    .await
    .unwrap();
    state.jobs = jobs.clone();
    let router = melodico_server::app(state);
    jobs.start("restore", Trigger::User(id)).await.unwrap();
    for path in ["restore", "backup"] {
        let request = Request::post(format!("/api/admin/{path}"))
            .header("cookie", &cookie)
            .header("sec-fetch-site", "same-origin")
            .header("content-type", "application/json")
            .body(Body::from(json!({"file": NAME}).to_string()))
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), 409);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap()["error"]["code"],
            "job_running"
        );
    }
    jobs.stop(Duration::from_secs(2)).await;
    app.stop().await;
}

async fn login(base: &str) -> Client {
    let client = Client::builder()
        .cookie_store(true)
        .no_proxy()
        .build()
        .unwrap();
    let response = post(
        &client,
        base,
        "auth/login",
        json!({
            "username": "admin", "password": "correct horse battery"
        }),
    )
    .await;
    assert!(response.status().is_success());
    client
}

#[tokio::test]
async fn exit_75_then_restart_restores_users_and_sessions_and_keeps_an_undo_copy() {
    use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

    melodico_providers::install_crypto_provider();
    let dir = tempfile::tempdir().unwrap();
    let password = dir.path().join("password");
    fs::write(&password, "correct horse battery\n").unwrap();
    let data = dir.path().join("data");
    let env = [
        ("MELODICO_DATA_DIR", data.to_str().unwrap()),
        ("MELODICO_INITIAL_ADMIN__USERNAME", "admin"),
        (
            "MELODICO_INITIAL_ADMIN__PASSWORD_FILE",
            password.to_str().unwrap(),
        ),
        ("MELODICO_JOBS__SCHEDULED", "false"),
    ];
    let mut server = Server::start(&env);
    let base = format!("http://{}", server.listen);
    let admin = login(&base).await;
    let start = Instant::now();
    while server_info(&admin, &base).await["last_backup"].is_null() {
        pause(start).await;
    }
    let boot = server_info(&admin, &base).await["boot_id"].take();
    assert!(boot.is_string());
    assert_eq!(server_info(&admin, &base).await["boot_id"], boot);
    // The file can appear before the backup job releases its lock on restore.
    let backups = data.join("backups");
    let response = post(&admin, &base, "admin/backup", Value::Null).await;
    let options = SqliteConnectOptions::new()
        .filename(data.join("melodico.db"))
        .read_only(true);
    let db = sqlx::SqlitePool::connect_with(options).await.unwrap();
    assert_eq!(wait_for_job(&db, response).await, "done");
    db.close().await;
    let info = server_info(&admin, &base).await;
    let file = info["backups"]["latest"]["file"].as_str().unwrap();
    let late = login(&base).await;
    let created = post(
        &admin,
        &base,
        "admin/users",
        json!({
            "username": "later", "password": "another test password", "role": "user"
        }),
    )
    .await;
    assert_eq!(created.status(), 201);
    assert_eq!(restore(&admin, &base, file).await.status(), 202);
    let start = Instant::now();
    let status = loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            break status;
        }
        pause(start).await;
    };
    assert_eq!(status.code(), Some(75));
    let mut restarted = Server::start(&env);
    let base = format!("http://{}", restarted.listen);
    let info = server_info(&admin, &base).await;
    assert_ne!(info["boot_id"], boot);
    assert_eq!(info["restored_from"], file);
    let users = get(&admin, &base, "admin/users").await;
    assert_eq!(users["users"].as_array().unwrap().len(), 1);
    assert_eq!(
        late.get(format!("{base}/api/auth/me"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let undo = info["backups"]["latest"]["file"].as_str().unwrap();
    let options = SqliteConnectOptions::new()
        .filename(backups.join(undo))
        .read_only(true);
    let mut conn = SqliteConnection::connect_with(&options).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE username = 'later'")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(count, 1);
    assert!(restarted.stop().success());
}

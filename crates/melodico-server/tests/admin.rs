//! What only an admin may do: backups, exports, updates of the radio catalog, confirming a removal.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::TestApp;
use reqwest::Method;
use serde_json::Value;

/// `method path` from a page of the app, with the cookies of `client`.
async fn send(
    app: &TestApp,
    client: &reqwest::Client,
    method: Method,
    path: &str,
) -> reqwest::Response {
    client
        .request(method, app.url(path))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap()
}

/// Checks that only an admin may `method path`; the client of an admin.
async fn only_admins(app: &TestApp, method: Method, path: &str) -> reqwest::Client {
    let anonymous = send(app, &app.client, method.clone(), path).await;
    assert_eq!(anonymous.status(), 401, "{method} {path}");
    let (_, user) = app.user(&format!("user-{method}-{path}"), "user").await;
    let user = send(app, &user, method.clone(), path).await;
    assert_eq!(user.status(), 403, "{method} {path}");
    let error: Value = user.json().await.unwrap();
    assert_eq!(error["error"]["code"], "forbidden");
    app.user(&format!("admin-{method}-{path}"), "admin").await.1
}

/// Starts the job of `path` as `admin` and returns its id.
async fn start(app: &TestApp, admin: &reqwest::Client, path: &str) -> i64 {
    let response = send(app, admin, Method::POST, path).await;
    assert_eq!(response.status(), 202, "{path}");
    let started: Value = response.json().await.unwrap();
    started["job_id"].as_i64().unwrap()
}

#[tokio::test]
async fn only_an_admin_runs_a_backup() {
    let app = TestApp::start().await;
    let admin = only_admins(&app, Method::POST, "/api/admin/backup").await;
    start(&app, &admin, "/api/admin/backup").await;
    let backups = app.data_dir().join("backups");
    let start = Instant::now();
    let snapshot = loop {
        let found = std::fs::read_dir(&backups).ok().and_then(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().into_string().unwrap())
                .find(|name| {
                    name.starts_with("melodico-")
                        && Path::new(name).extension().is_some_and(|e| e == "db")
                })
        });
        if let Some(name) = found {
            break name;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no snapshot");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(
        snapshot.len(),
        "melodico-20261207-0330.db".len(),
        "{snapshot}"
    );
    app.stop().await;
}

#[tokio::test]
async fn only_an_admin_exports_and_downloads_the_data() {
    let app = TestApp::start().await;
    let admin = only_admins(&app, Method::POST, "/api/admin/export").await;
    only_admins(&app, Method::GET, "/api/admin/export").await;
    let none = send(&app, &admin, Method::GET, "/api/admin/export").await;
    assert_eq!(none.status(), 404);

    start(&app, &admin, "/api/admin/export").await;
    let start = Instant::now();
    let download = loop {
        let response = send(&app, &admin, Method::GET, "/api/admin/export").await;
        if response.status() == 200 {
            break response;
        }
        assert_eq!(response.status(), 404);
        assert!(start.elapsed() < Duration::from_secs(10), "no export");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let header = |name: &str| download.headers()[name].to_str().unwrap().to_owned();
    assert_eq!(header("content-type"), "application/gzip");
    let disposition = header("content-disposition");
    assert!(
        disposition.starts_with(r#"attachment; filename="melodico-export-"#),
        "{disposition}"
    );
    let body = download.bytes().await.unwrap();
    assert_eq!(body[..2], [0x1f, 0x8b], "gzip");
    app.stop().await;
}

#[tokio::test]
async fn only_an_admin_updates_the_radio_catalog() {
    let app = TestApp::start().await;
    let admin = only_admins(&app, Method::POST, "/api/admin/radio/catalog").await;
    let id = start(&app, &admin, "/api/admin/radio/catalog").await;
    let (kind, triggered_by, admin_id): (String, String, i64) = sqlx::query_as(
        "SELECT kind, triggered_by, (SELECT id FROM users WHERE role = 'admin') \
         FROM jobs WHERE id = ?",
    )
    .bind(id)
    .fetch_one(app.db.read())
    .await
    .unwrap();
    assert_eq!(
        (kind.as_str(), triggered_by),
        ("radio_catalog", format!("user:{admin_id}"))
    );
    app.stop().await;
}

#[tokio::test]
async fn only_an_admin_sees_the_update_of_the_radio_catalog_running() {
    let app = TestApp::start().await;
    let path = "/api/admin/radio/catalog";
    let admin = only_admins(&app, Method::GET, path).await;
    let state = |response: reqwest::Response| async move {
        assert_eq!(response.status(), 200);
        response.json::<Value>().await.unwrap()
    };
    let idle = state(send(&app, &admin, Method::GET, path).await).await;
    assert_eq!(idle, serde_json::json!({ "running": null }));
    // The weekly update, halfway: a page opened now shows it before its next `job.progress`.
    sqlx::query(
        "INSERT INTO jobs (id, kind, state, progress, counters, triggered_by) VALUES \
         (1007, 'radio_catalog', 'failed', 0, '{}', 'schedule'), \
         (1008, 'radio_catalog', 'running', 40, '{\"stations\":20000}', 'schedule'), \
         (1009, 'scan', 'running', 10, '{}', 'schedule')",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let running = state(send(&app, &admin, Method::GET, path).await).await;
    assert_eq!(
        running,
        serde_json::json!({ "running": { "id": 1008, "percent": 40, "counters": { "stations": 20000 } } })
    );
    app.stop().await;
}

#[tokio::test]
async fn only_an_admin_confirms_the_removal_of_missing_tracks() {
    let app = TestApp::start().await;
    let path = "/api/admin/library/confirm-removal";
    let admin = only_admins(&app, Method::POST, path).await;
    let response = send(&app, &admin, Method::POST, path).await;
    assert_eq!(response.status(), 204);
    let value: String =
        sqlx::query_scalar("SELECT value FROM settings WHERE key = 'scan.confirm_removal'")
            .fetch_one(app.db.read())
            .await
            .unwrap();
    assert_eq!(value, "true");
    app.stop().await;
}

#[tokio::test]
async fn audiobook_removal_confirmation_has_its_own_scope() {
    let app = TestApp::launch(common::Launch {
        audiobooks: true,
        ..common::Launch::default()
    })
    .await;
    let path = "/api/admin/audiobooks/confirm-removal";
    let admin = only_admins(&app, Method::POST, path).await;
    assert_eq!(send(&app, &admin, Method::POST, path).await.status(), 204);
    let keys = sqlx::query_scalar::<_, String>(
        "SELECT key FROM settings WHERE key IN ('scan.confirm_removal', 'scan.confirm_audiobook_removal')",
    )
    .fetch_all(app.db.read())
    .await
    .unwrap();
    assert_eq!(keys, ["scan.confirm_audiobook_removal"]);
    app.stop().await;
}

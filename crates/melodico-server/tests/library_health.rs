//! The read-only reports in the music library settings.

mod common;

use common::TestApp;
use common::http::{send, send_json};
use common::{library, subsonic};
use reqwest::{Client, Method};
use serde_json::{Value, json};

const HEALTH: &str = "/api/admin/library/health";
const MISSING: &str = "/api/admin/library/health/missing";
const UNREADABLE: &str = "/api/admin/library/health/unreadable";
const COPIES: &str = "/api/admin/library/health/copies";
const GROUP: &str = "/api/admin/library/health/copies/1";
const INCOMPLETE: &str = "/api/admin/library/health/incomplete";

async fn report(app: &TestApp, client: &Client, path: &str) -> Value {
    let response = send(app, client, Method::GET, path, None).await;
    assert_eq!(response.status(), 200, "{path}");
    assert_eq!(response.headers()["cache-control"], "no-store");
    response.json().await.unwrap()
}

#[tokio::test]
async fn missing_tracks_are_private_and_paginated() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    assert_eq!(report(&app, &admin, HEALTH).await["missing"], 0);
    assert_eq!(report(&app, &admin, HEALTH).await["incomplete"], 0);
    assert_eq!(
        report(&app, &admin, MISSING).await,
        json!({"total": 0, "items": [], "next": null, "missing_days": 365})
    );

    library::load(&app.db).await;
    sqlx::raw_sql(
        "INSERT INTO settings (key, value) VALUES ('scan.missing_days', '7'),
                                                  ('scan.confirm_removal', 'true');
         WITH RECURSIVE n(i) AS (SELECT 5 UNION ALL SELECT i+1 FROM n WHERE i < 104)
         INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                             title, sort_title, codec, container, is_lossless, is_hires, missing_since)
         SELECT i, 3, 5, CASE WHEN i = 5 THEN '/private/root/song' ELSE i || '.mp3' END,
                1, 0, 'private fingerprint', 'Hidden', 'Hidden', 'mp3', 'mp3', 0, 0, 400 FROM n",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    assert_eq!(report(&app, &admin, HEALTH).await["missing"], 101);
    let first = report(&app, &admin, &format!("{MISSING}?limit=501")).await;
    assert_eq!(first["total"], 101);
    assert_eq!(first["missing_days"], 7);
    assert_eq!(first["items"].as_array().unwrap().len(), 100);
    assert_eq!(
        first["items"][0],
        json!({
            "id": 4, "path": "Nina Simone/Gone/01 Lost.mp3", "missing_since": 400,
            "eligible_at": 400 + 7 * 86_400
        })
    );
    assert_eq!(first["items"][1]["id"], 5);
    assert!(first["items"][1]["path"].is_null());
    assert!(!first.to_string().contains("private"));
    let cursor = first["next"].as_str().unwrap();
    let last = report(&app, &admin, &format!("{MISSING}?cursor={cursor}")).await;
    assert_eq!(last["total"], 101);
    assert_eq!(last["items"].as_array().unwrap().len(), 1);
    assert_eq!(last["items"][0]["id"], 104);
    assert!(last["next"].is_null());

    let bad = format!("{MISSING}?cursor=invalid");
    let (status, error) = send_json(&app, &admin, Method::GET, &bad, None).await;
    assert_eq!(status, 422);
    assert_eq!(error["error"]["code"], "invalid_request");
    let approved: String =
        sqlx::query_scalar("SELECT value FROM settings WHERE key = 'scan.confirm_removal'")
            .fetch_one(app.db.read())
            .await
            .unwrap();
    assert_eq!(approved, "true");
    let (status, tracks) = send_json(&app, &admin, Method::GET, "/api/tracks", None).await;
    assert_eq!(status, 200);
    assert_eq!(tracks["total"], 3);
    let (_, params) = subsonic::app_of(&app, "bruno", "admin").await;
    let missing = subsonic::call(&app, "getSong", &format!("{params}&id=tr-4")).await;
    assert_eq!(missing["error"]["code"], 70);
    app.stop().await;
}

#[tokio::test]
async fn all_reports_require_an_admin_with_music_at_each_request() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (id, admin) = app.user("ada", "admin").await;
    let (_, user) = app.user("lia", "user").await;
    let (_, listener) = app.user("mario", "listener").await;
    for path in [HEALTH, MISSING, UNREADABLE, COPIES, GROUP, INCOMPLETE] {
        if path != GROUP {
            report(&app, &admin, path).await;
        }
    }
    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    for path in [HEALTH, MISSING, UNREADABLE, COPIES, GROUP, INCOMPLETE] {
        for (client, expected, code) in [
            (&app.client, 401, "unauthorized"),
            (&user, 403, "forbidden"),
            (&listener, 403, "forbidden"),
            (&admin, 403, "forbidden_library"),
        ] {
            let (status, body) = send_json(&app, client, Method::GET, path, None).await;
            assert_eq!(status, expected, "{path}");
            assert_eq!(body["error"]["code"], code);
            assert!(!body.to_string().contains("Lost"));
        }
    }
    app.stop().await;
}

#[tokio::test]
async fn read_issues_keep_scope_and_hide_invalid_paths() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let empty = report(&app, &admin, UNREADABLE).await;
    assert_eq!(empty["total"], 0);
    assert!(empty["latest"].is_null());
    sqlx::raw_sql(
        r#"
        INSERT INTO scan_issues(id,path,phase,category,observed_at) VALUES
          (1,'A/file.flac','tags','format',5),(2,'/private/secret','walk','unknown',5);
        INSERT INTO scan_issue_scope VALUES(1,5,'["A","../private"]',2,2,0);
    "#,
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let summary = report(&app, &admin, HEALTH).await;
    assert_eq!(summary["unreadable"], 2);
    assert!(!summary.to_string().contains("file.flac"));
    let first = report(&app, &admin, &format!("{UNREADABLE}?limit=1")).await;
    assert_eq!(first["total"], 2);
    assert_eq!(first["latest"]["folders"], json!(["A"]));
    assert!(first["items"][0]["path"].is_null());
    assert_eq!(first["items"][0]["category"], "unknown");
    assert!(!first.to_string().contains("private"));
    let cursor = first["next"].as_str().unwrap();
    let last = report(&app, &admin, &format!("{UNREADABLE}?cursor={cursor}")).await;
    assert_eq!(last["items"][0]["path"], "A/file.flac");
    assert!(last["next"].is_null());
    app.stop().await;
}

#[tokio::test]
async fn only_the_requested_group_shows_its_paths() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    library::load(&app.db).await;
    sqlx::raw_sql(
        "UPDATE tracks SET fingerprint='2000:00000000000000000000000000000001',file_size=2000 WHERE id<>2;
         UPDATE tracks SET path='/private/file' WHERE id=3;"
    ).execute(app.db.write()).await.unwrap();
    let summary = report(&app, &admin, HEALTH).await;
    assert_eq!(summary["copies"], 1);
    assert_eq!(summary["copy_files"], 2);
    let groups = report(&app, &admin, COPIES).await;
    assert_eq!(
        groups,
        json!({"items":[{"id":1,"title":"So What","files":2}],"next":null,"total":1,"files":2})
    );
    let first = report(&app, &admin, &format!("{GROUP}?limit=1")).await;
    assert_eq!(first["total"], 2);
    assert_eq!(first["items"][0]["id"], 1);
    let cursor = first["next"].as_str().unwrap();
    let last = report(&app, &admin, &format!("{GROUP}?cursor={cursor}")).await;
    assert_eq!(last["items"][0]["id"], 3);
    assert!(last["items"][0]["path"].is_null());
    assert!(!last.to_string().contains("private"));
    assert!(last["next"].is_null());
    sqlx::query("UPDATE tracks SET missing_since=1 WHERE id=3")
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(
        send(&app, &admin, Method::GET, GROUP, None).await.status(),
        404
    );
    assert_eq!(report(&app, &admin, HEALTH).await["copies"], 0);
    app.stop().await;
}

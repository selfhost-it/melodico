//! Effective root permissions and write checks are restricted to library administrators.

mod common;

use std::fs;
use std::path::Path;

use common::http::{send, send_json};
use common::{Launch, TestApp};
use melodico_core::config::media::{MediaRoot, Reason};
use reqwest::{Client, Method};
use serde_json::{Value, json};

const LIST: &str = "/api/admin/library/access";
const MUSIC: &str = "/api/admin/library/access/music";
const BOOKS: &str = "/api/admin/library/access/audiobooks";

async fn list(app: &TestApp, client: &Client) -> Value {
    let response = send(app, client, Method::GET, LIST, None).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let body: Value = response.json().await.unwrap();
    assert!(!body.to_string().contains(app.data_dir().to_str().unwrap()));
    body
}

async fn check(app: &TestApp, client: &Client, url: &str, action: &str) -> Value {
    let body = json!({"action":action});
    let (status, data) = send_json(app, client, Method::POST, url, Some(body)).await;
    assert_eq!(status, 200, "{data}");
    data
}

#[tokio::test]
async fn requires_admin_and_access_to_the_requested_library() {
    let app = TestApp::start().await;
    let (id, admin) = app.user("ada", "admin").await;
    let (_, user) = app.user("iris", "user").await;
    let (_, listener) = app.user("max", "listener").await;
    let request = json!({"action":"recheck"});
    for (client, expected) in [(&app.client, 401), (&user, 403), (&listener, 403)] {
        let (status, _) = send_json(&app, client, Method::GET, LIST, None).await;
        assert_eq!(status, expected);
        let (status, _) = send_json(&app, client, Method::POST, MUSIC, Some(request.clone())).await;
        assert_eq!(status, expected);
    }
    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let (status, data) = send_json(&app, &admin, Method::POST, MUSIC, Some(request)).await;
    assert_eq!(status, 403);
    assert_eq!(data["error"]["code"], "forbidden_library");
    let reports = list(&app, &admin).await;
    assert_eq!(reports.as_array().unwrap().len(), 1);
    assert_eq!(reports[0]["preliminary"]["root"], "audiobooks");
    assert_eq!(reports[0]["preliminary"]["access"], "unconfigured");
    app.stop().await;
}

#[tokio::test]
async fn no_caller_chosen_paths_or_implicit_probes() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let modified = || fs::metadata(app.music_dir()).unwrap().modified().unwrap();
    let before = modified();
    for (url, body) in [
        (MUSIC, json!({"action":"select", "path":"forbidden"})),
        (MUSIC, json!({"action":"other"})),
        (
            "/api/admin/library/access/other",
            json!({"action":"select"}),
        ),
    ] {
        let (status, _) = send_json(&app, &admin, Method::POST, url, Some(body)).await;
        assert!(matches!(status, 400 | 422), "{status}");
    }
    let status = list(&app, &admin).await;
    assert_eq!(status[0]["preliminary"]["access"], "appears_writable");
    assert!(status[0]["last_probe"].is_null());
    let absent = check(&app, &admin, BOOKS, "recheck").await;
    assert_eq!(absent["preliminary"]["access"], "unconfigured");
    assert!(absent["last_probe"].is_null());
    assert_eq!(modified(), before);
    app.stop().await;
}

#[tokio::test]
async fn real_probes_are_scoped_and_preliminary_checks_preserve_the_last_result() {
    let app = TestApp::launch(Launch {
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    let (_, admin) = app.user("ada", "admin").await;
    let settings = "/api/admin/settings";
    let before = send_json(&app, &admin, Method::GET, settings, None).await;
    let missing = check(&app, &admin, BOOKS, "recheck").await;
    assert_eq!(missing["preliminary"]["access"], "unreachable");
    assert_eq!(missing["last_probe"]["writable"], false);
    assert_eq!(missing["last_probe"]["failure"]["reason"], "missing");
    fs::create_dir(app.state.audiobooks_dir.as_ref().unwrap()).unwrap();

    let selection = check(&app, &admin, MUSIC, "select").await;
    assert_eq!(selection["last_probe"]["writable"], true);
    assert!(selection["last_probe"]["checked_at"].is_number());
    assert_eq!(fs::read_dir(app.music_dir()).unwrap().count(), 0);
    let status = list(&app, &admin).await;
    assert_eq!(status[0]["last_probe"], selection["last_probe"]);
    assert_eq!(status[1]["last_probe"], missing["last_probe"]);
    assert_eq!(status[1]["preliminary"]["access"], "appears_writable");
    let fixed = check(&app, &admin, BOOKS, "recheck").await;
    assert_eq!(fixed["last_probe"]["writable"], true);
    assert_eq!(
        send_json(&app, &admin, Method::GET, settings, None).await,
        before
    );
    app.stop().await;
}

#[tokio::test]
async fn recheck_only_visits_known_failures_and_preserves_unresolved_issues() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let checks = &app.state.media_access;
    for (id, path) in [(1, "one"), (1, "one"), (2, "two")] {
        checks
            .saved(
                MediaRoot::Music,
                id,
                Path::new(path),
                Err(Reason::PermissionDenied),
            )
            .await
            .unwrap();
    }
    fs::create_dir(app.music_dir().join("one")).unwrap();
    let selected = check(&app, &admin, MUSIC, "select").await;
    assert_eq!(selected["partial"], true);
    assert_eq!(selected["affected_works"], 2);
    assert_eq!(selected["last_probe"]["folders_checked"], 0);
    let first = check(&app, &admin, MUSIC, "recheck").await;
    assert_eq!(first["last_probe"]["folders_checked"], 2);
    assert_eq!(first["partial"], true);
    assert_eq!(first["affected_works"], 1);
    assert_eq!(
        first["problems"],
        json!([{"work_id":2,"folder":"two","reason":"missing","stage":"open_folder"}])
    );
    fs::create_dir(app.music_dir().join("two")).unwrap();
    let second = check(&app, &admin, MUSIC, "recheck").await;
    assert_eq!(second["last_probe"]["folders_checked"], 1);
    assert_eq!(second["partial"], false);
    assert_eq!(second["affected_works"], 0);
    app.stop().await;
}

#[tokio::test]
async fn checking_access_writes_only_to_the_root_and_known_failed_folders() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    let scans = || {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM jobs WHERE kind='scan'")
            .fetch_one(app.db.read())
    };
    let before = scans().await.unwrap();
    let known = [17, 2901, 7999];
    sqlx::raw_sql(
        "WITH RECURSIVE seq(id) AS (SELECT 1 UNION ALL SELECT id+1 FROM seq WHERE id<8000)
         INSERT INTO folders(id,path,name,mtime) SELECT id,'Album '||id,'Album '||id,0 FROM seq;
         INSERT INTO albums(id,folder_id,title,sort_title,track_count)
         SELECT id,id,name,name,1 FROM folders;",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    for id in 1..=8000 {
        let name = format!("Album {id}");
        fs::create_dir(root.join(&name)).unwrap();
        if known.contains(&id) {
            app.state
                .media_access
                .saved(
                    MediaRoot::Music,
                    id,
                    Path::new(&name),
                    Err(Reason::PermissionDenied),
                )
                .await
                .unwrap();
        }
    }
    let report = check(&app, &admin, MUSIC, "recheck").await;
    assert_eq!(report["last_probe"]["writable"], true);
    assert_eq!(report["last_probe"]["folders_checked"], known.len());
    assert_eq!(report["affected_works"], 0);
    for id in known {
        let dir = root.join(format!("Album {id}"));
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    }
    let again = check(&app, &admin, MUSIC, "recheck").await;
    assert_eq!(again["last_probe"]["folders_checked"], 0);
    assert_eq!(scans().await.unwrap(), before);
    app.stop().await;
}

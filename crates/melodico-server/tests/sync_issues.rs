//! Dismissals are private to the server and shared across authorized administrators.
mod common;
use common::{
    TestApp,
    http::{send, send_json},
};
use melodico_scanner::scan;
use reqwest::{Client, Method};
use serde_json::{Value, json};
use std::fs;
use synthlib::format::{self, Tone};

const URL: &str = "/api/admin/library/issues";

async fn list(app: &TestApp, client: &Client, query: &str) -> Value {
    let response = send(app, client, Method::GET, &format!("{URL}{query}"), None).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let data: Value = response.json().await.unwrap();
    let text = data.to_string();
    assert!(!text.contains(app.music_dir().to_str().unwrap()));
    assert!(!text.contains("private-content"));
    data
}

async fn act(app: &TestApp, client: &Client, id: &Value, action: &str) -> u16 {
    send_json(
        app,
        client,
        Method::POST,
        &format!("{URL}/{id}"),
        Some(json!({"action":action})),
    )
    .await
    .0
}

fn add(app: &TestApp, name: &str, hz: u32, doc: &Value) -> std::path::PathBuf {
    let folder = app.music_dir().join(name);
    fs::create_dir_all(&folder).unwrap();
    format::encode(
        format::by_name("flac-16-44").unwrap(),
        Tone {
            frequency: hz,
            seconds: 1,
        },
        &folder.join("01.flac"),
    )
    .unwrap();
    let path = folder.join("melodico.json");
    fs::write(&path, doc.to_string()).unwrap();
    path
}

fn album(version: i64) -> Value {
    json!({"format":"melodico","schemaVersion":version,"type":"album","album":{"title":{"source":"manual","value":"Record"}}})
}

async fn rescan(app: &TestApp) {
    scan(&app.db, &app.events, &app.music_dir()).await.unwrap();
}

#[tokio::test]
async fn shared_dismissal_survives_scans_but_not_recurrence_between_reads() {
    let app = TestApp::start().await;
    let (_, a) = app.user("ada", "admin").await;
    let (_, b) = app.user("bess", "admin").await;
    let (id, restricted) = app.user("dora", "admin").await;
    let (_, user) = app.user("lin", "user").await;
    sqlx::query("UPDATE users SET lib_music=0 WHERE id=?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(list(&app, &a, "").await["open"], 0);
    let mut invalid = album(1);
    invalid["album"]["year"] = json!({"source":"manual","value":"private-content"});
    let path = add(&app, "First", 311, &invalid);
    let future = add(&app, "Second", 457, &album(999));
    rescan(&app).await;
    let modified = || {
        fs::metadata(path.parent().unwrap())
            .unwrap()
            .modified()
            .unwrap()
    };
    let old = modified();
    let counts = list(&app, &a, "?limit=0").await;
    assert_eq!(counts["open"], 2, "{counts}");
    assert_eq!(counts["items"], json!([]));
    let now = list(&app, &a, "").await;
    let get = |kind: &str| {
        now["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["kind"] == kind)
            .unwrap()
    };
    let invalid = get("invalid");
    assert_eq!(invalid["folder"], "First");
    assert_eq!(
        invalid["detail"],
        "expected integer at /album/year/value, found string"
    );
    assert_eq!(get("future")["detail"], "999");
    let id = &invalid["id"];
    assert_eq!(
        list(&app, &a, "?limit=1&offset=1").await["items"][0],
        now["items"][1]
    );
    assert_eq!(list(&app, &restricted, "").await["open"], 0);
    assert_eq!(act(&app, &restricted, id, "ignore").await, 409);
    assert_eq!(
        send(&app, &user, Method::GET, URL, None).await.status(),
        403
    );
    assert_eq!(act(&app, &user, id, "ignore").await, 403);
    assert_eq!(act(&app, &a, id, "edition").await, 409);
    assert_eq!(act(&app, &a, id, "ignore").await, 204);
    assert_eq!(modified(), old);
    rescan(&app).await;
    let ignored = list(&app, &b, "?state=ignored").await;
    assert_eq!(ignored["open"], 1);
    assert_eq!(ignored["ignored"], 1);
    assert_eq!(ignored["items"][0]["id"], *id);
    assert!(ignored["items"][0]["ignored_at"].is_number());
    assert_eq!(act(&app, &b, &get("future")["id"], "refresh").await, 204);
    assert_eq!(fs::read_to_string(&future).unwrap(), album(999).to_string());
    fs::write(&future, album(1).to_string()).unwrap();
    assert_eq!(act(&app, &a, &get("future")["id"], "refresh").await, 204);
    assert_eq!(list(&app, &b, "").await["open"], 0);
    // No administrator polls between these scans.
    let broken = fs::read(&path).unwrap();
    fs::write(&path, album(1).to_string()).unwrap();
    rescan(&app).await;
    fs::write(&path, broken).unwrap();
    rescan(&app).await;
    assert_eq!(act(&app, &b, id, "ignore").await, 409);
    let again = list(&app, &a, "").await;
    assert_eq!(again["open"], 1, "{again}");
    assert_ne!(again["items"][0]["id"], *id);
    assert_eq!(again["ignored"], 0);
    assert_eq!(again["resolved"], 2);
    let resolved = list(&app, &a, "?state=resolved").await;
    assert!(resolved["items"][0]["resolved_at"].is_number());
    assert_eq!(
        list(&app, &restricted, "?state=resolved").await["resolved"],
        0
    );
    app.stop().await;
}

#[tokio::test]
async fn disk_full_is_one_incident_and_does_not_hide_unrelated_errors() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    add(&app, "One", 300, &album(1));
    add(&app, "Two", 450, &album(999));
    rescan(&app).await;
    sqlx::raw_sql(r#"
        INSERT INTO settings(key,value) VALUES('storage.music.metadata','"album"')
        ON CONFLICT(key) DO UPDATE SET value=excluded.value;
        UPDATE album_documents SET state=json_set(state,'$.pending',json('true'),'$.failure','out_of_space');
    "#).execute(app.db.write()).await.unwrap();
    let report = list(&app, &admin, "").await;
    assert_eq!(report["open"], 2, "{report}");
    let rows = report["items"].as_array().unwrap();
    let full = rows.iter().find(|i| i["kind"] == "root").unwrap();
    assert_eq!(full["pending"], 2);
    assert!(full["work_id"].is_null());
    assert_eq!(full["reason"], "out_of_space");
    assert!(rows.iter().any(|i| i["kind"] == "future"));
    app.stop().await;
}

#[tokio::test]
async fn choosing_database_is_quiet_and_a_new_outage_after_recheck_has_its_own_id() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    let moved = root.with_file_name("offline");
    fs::rename(&root, &moved).unwrap();
    assert_eq!(list(&app, &admin, "").await["open"], 0);
    sqlx::query(
        r#"INSERT INTO settings(key,value) VALUES('storage.music.metadata','"album"')
        ON CONFLICT(key) DO UPDATE SET value=excluded.value"#,
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let old = list(&app, &admin, "").await;
    assert_eq!(old["open"], 1);
    let id = &old["items"][0]["id"];
    assert_eq!(act(&app, &admin, id, "ignore").await, 204);
    fs::rename(&moved, &root).unwrap();
    let result = send_json(
        &app,
        &admin,
        Method::POST,
        "/api/admin/library/access/music",
        Some(json!({"action":"recheck"})),
    )
    .await;
    assert_eq!(result.1["last_probe"]["writable"], true);
    fs::rename(&root, &moved).unwrap();
    let next = list(&app, &admin, "").await;
    assert_eq!(next["open"], 1);
    assert_eq!(next["ignored"], 0);
    assert_ne!(next["items"][0]["id"], *id);
    fs::rename(&moved, &root).unwrap();
    app.stop().await;
}

#[tokio::test]
async fn recurring_basename_collisions_reopen_even_without_cached_text() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let folder = app.music_dir().join("Set");
    let file = add(&app, "Set", 311, &album(2));
    fs::remove_file(file).unwrap();
    format::encode(
        format::by_name("mp3-cbr-320").unwrap(),
        Tone {
            frequency: 470,
            seconds: 1,
        },
        &folder.join("01.mp3"),
    )
    .unwrap();
    rescan(&app).await;
    let first = list(&app, &admin, "").await;
    assert_eq!(first["open"], 2, "{first}");
    let rows = first["items"].as_array().unwrap();
    assert_ne!(rows[0]["detail"], rows[1]["detail"]);
    for row in rows {
        assert_eq!(row["kind"], "lyrics_ambiguous");
        assert_eq!(act(&app, &admin, &row["id"], "ignore").await, 204);
    }
    fs::rename(folder.join("01.flac"), folder.join("02.flac")).unwrap();
    rescan(&app).await;
    fs::rename(folder.join("02.flac"), folder.join("01.flac")).unwrap();
    rescan(&app).await;
    let next = list(&app, &admin, "").await;
    assert_eq!(next["open"], 2, "{next}");
    assert_eq!(next["resolved"], 2);
    app.stop().await;
}

#[tokio::test]
async fn only_resolved_alerts_expire_thirty_days_after_resolution() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    add(&app, "First", 311, &album(999));
    add(&app, "Second", 457, &album(999));
    rescan(&app).await;
    let current = list(&app, &admin, "").await;
    let ignored = &current["items"][0]["id"];
    assert_eq!(act(&app, &admin, ignored, "ignore").await, 204);
    sqlx::raw_sql(
        "UPDATE sync_issues SET detected_at=unixepoch('now','-60 days'),
          ignored_at=CASE WHEN ignored_at IS NOT NULL THEN unixepoch('now','-59 days') END;
         INSERT INTO sync_issues(library,slot,revision,summary,detected_at,resolved_at)
         SELECT library,slot,revision,summary,detected_at,
           unixepoch('now',CASE WHEN ignored_at IS NULL THEN '-31 days' ELSE '-29 days' END)
         FROM sync_issues;",
    )
    .execute(app.db.write())
    .await
    .unwrap();

    // A full scan cleans up even if no administrator has opened the menu.
    rescan(&app).await;
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM sync_issues")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(remaining, 3);
    let history = list(&app, &admin, "?state=resolved").await;
    assert_eq!(history["resolved"], 1);
    assert_eq!(history["items"][0]["folder"], current["items"][0]["folder"]);

    // Refreshing alerts also expires history between scheduled scans.
    sqlx::query("UPDATE sync_issues SET resolved_at=unixepoch('now','-30 days') WHERE resolved_at IS NOT NULL")
        .execute(app.db.write())
        .await
        .unwrap();
    let alerts = list(&app, &admin, "?state=ignored").await;
    assert_eq!(alerts["resolved"], 0);
    assert_eq!(alerts["open"], 1);
    assert_eq!(alerts["ignored"], 1);
    assert_eq!(&alerts["items"][0]["id"], ignored);
    app.stop().await;
}

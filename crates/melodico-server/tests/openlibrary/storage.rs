use super::{portable::scan, *};
use common::{TestApp, http::send_json};
use melodico_core::{
    jobs::Trigger,
    settings::{
        self,
        storage::{Category, Destination},
    },
};
use reqwest::Method;
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

const ACCESS: &str = "/api/admin/library/access";
const CHECK: &str = "/api/admin/library/access/audiobooks";
const ISSUES: &str = "/api/admin/library/issues";
const TRANSFER: &str = "/api/admin/library/transfer";
const PREVIEW: &str = "/api/admin/library/transfer/preview";
const SETTINGS: &str = "/api/admin/settings";

pub(super) async fn setup(server: &MockServer) -> (TestApp, i64, reqwest::Client, i64) {
    catalog(server).await;
    let app = TestApp::start_openlibrary(server.uri().parse().unwrap()).await;
    let (uid, admin) = app.user("ada", "admin").await;
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    synthlib::audiobooks::build(root).unwrap();
    fs::create_dir_all(app.music_dir()).unwrap();
    scan(&app, Trigger::Watcher).await;
    let id = sqlx::query_scalar("SELECT id FROM audiobooks WHERE title='The Lighthouse'")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    (app, uid, admin, id)
}

async fn wait(app: &TestApp, admin: &reqwest::Client) -> Value {
    tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            let (code, report) = send_json(app, admin, Method::GET, TRANSFER, None).await;
            assert_eq!(code, 200, "{report}");
            if report["last"]["state"] != "running" {
                return report["last"].clone();
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn independent_book_preview_export_and_revocation() {
    let server = MockServer::start().await;
    let (app, uid, admin, id) = setup(&server).await;
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    let folder = root.join("Northern Tales 2");
    let file = folder.join("melodico.json");
    let image = folder.join("cover.jpg");
    let input = json!({"work_id":"OL1W","edition_id":"OL2M","use_cover":true});
    post(&app, &admin, "import", id, input, 200).await;
    let calls = server.received_requests().await.unwrap().len();
    let before = fs::metadata(&folder).unwrap().modified().unwrap();
    let payload =
        json!({"music":{"lyrics":"album"},"audiobooks":{"metadata":"album","covers":"album"}});
    let (code, report) =
        send_json(&app, &admin, Method::POST, PREVIEW, Some(payload.clone())).await;
    assert_eq!(code, 200, "{report}");
    assert_eq!(report[0]["category"], "music_lyrics");
    assert_eq!(report[1]["category"], "audiobook_metadata");
    assert!(
        report[1]["counts"]["available"].as_i64().unwrap() >= 2,
        "{report}"
    );
    assert!(report[1]["counts"]["bytes"].as_i64().unwrap() > 500);
    assert_eq!(report[2]["category"], "audiobook_covers");
    assert_eq!(report[2]["counts"]["available"], 1);
    assert_eq!(report[2]["counts"]["bytes"], jpeg().len());
    assert_eq!(fs::metadata(&folder).unwrap().modified().unwrap(), before);
    assert!(!file.exists() && !image.exists());
    let export = json!({"storage":payload,"export_existing":true});
    let (code, response) = send_json(&app, &admin, Method::PUT, SETTINGS, Some(export)).await;
    assert_eq!(code, 200, "{response}");
    let status = wait(&app, &admin).await;
    assert_eq!(status["state"], "done", "{status}");
    assert_eq!(status["written"], status["total"], "{status}");
    let bytes = fs::read(&file).unwrap();
    let doc = melodico_core::collection::read_audiobook(&bytes).unwrap();
    assert_eq!(doc["audiobook"]["openLibraryEdition"]["value"], "OL2M");
    assert_eq!(doc["cover"]["path"], "cover.jpg");
    assert_eq!(fs::read(&image).unwrap(), jpeg());
    let change = json!({"storage":{"audiobooks":{"metadata":"data"}}});
    let (_, response) = send_json(&app, &admin, Method::PUT, SETTINGS, Some(change)).await;
    assert_eq!(response["storage"]["audiobooks"]["covers"], "album");
    assert_eq!(response["storage"]["music"]["lyrics"], "album");
    let (_, report) = send_json(&app, &admin, Method::POST, PREVIEW, Some(payload.clone())).await;
    assert_eq!(report.as_array().unwrap().len(), 1);
    assert_eq!(
        report[0]["counts"]["matching"],
        status["total"].as_u64().unwrap() - 1,
        "{report}"
    );
    let change = json!({"storage":{"audiobooks":{"covers":"data"}}});
    assert_eq!(
        send_json(&app, &admin, Method::PUT, SETTINGS, Some(change))
            .await
            .0,
        200
    );
    assert_eq!(fs::read(&file).unwrap(), bytes);
    assert_eq!(fs::read(&image).unwrap(), jpeg());
    sqlx::query("UPDATE users SET lib_audiobooks=0 WHERE id=?")
        .bind(uid)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(
        send_json(&app, &admin, Method::POST, PREVIEW, Some(payload))
            .await
            .0,
        403
    );
    assert!(send_json(&app, &admin, Method::GET, TRANSFER, None).await.1["last"].is_null());
    let control = json!({"job_id":status["id"],"action":"resume"});
    assert_eq!(
        send_json(&app, &admin, Method::POST, TRANSFER, Some(control))
            .await
            .0,
        403
    );
    assert_eq!(server.received_requests().await.unwrap().len(), calls);
    app.stop().await;
}

async fn recheck(app: &TestApp, admin: &reqwest::Client, url: &str) -> (u16, Value) {
    send_json(
        app,
        admin,
        Method::POST,
        url,
        Some(json!({"action":"recheck"})),
    )
    .await
}

#[tokio::test]
async fn book_recheck_is_isolated_and_never_approves_a_new_file() {
    let server = MockServer::start().await;
    let (app, uid, admin, id) = setup(&server).await;
    let (_, user) = app.user("eve", "user").await;
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    let folder = root.join("Northern Tales 2");
    let file = folder.join("melodico.json");
    let check = |url| recheck(&app, &admin, url);
    let issues = || send_json(&app, &admin, Method::GET, ISSUES, None);
    let comparison = format!("/api/admin/library/audiobooks/{id}/comparison");
    let compare = || send_json(&app, &admin, Method::GET, &comparison, None);
    let choose = |data| send_json(&app, &admin, Method::POST, &comparison, Some(data));
    settings::save(
        &app.db,
        &[Category::AudiobookMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    post(
        &app,
        &admin,
        "import",
        id,
        json!({"work_id":"OL1W","edition_id":"OL2M","use_cover":false}),
        200,
    )
    .await;
    let calls = server.received_requests().await.unwrap().len();
    let (code, report) = send_json(&app, &admin, Method::GET, ACCESS, None).await;
    assert_eq!(code, 200, "{report}");
    assert_eq!(report[1]["affected_works"], 1, "{report}");
    assert_eq!(report[1]["saves"]["pending"], 1);
    assert_eq!(report[0]["affected_works"], 0);
    assert_eq!(issues().await.1["items"][0]["kind"], "access");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    let (_, music) = check("/api/admin/library/access/music").await;
    assert!(!file.exists());
    let external = json!({"format":"melodico","schemaVersion":1,"type":"audiobook","audiobook":{
        "title":{"value":"The Lighthouse","source":"tags"},"year":{"value":1984,"source":"manual"},"updatedAt":"2025-03-15T12:00:00Z"}});
    fs::write(&file, external.to_string()).unwrap();
    let (code, report) = check(CHECK).await;
    assert_eq!(code, 200, "{report}");
    assert_eq!(report["last_probe"]["folders_checked"], 1, "{report}");
    assert_eq!(report["retried"]["conflicts"], 1, "{report}");
    assert_eq!(fs::read_to_string(&file).unwrap(), external.to_string());
    let (_, report) = send_json(&app, &admin, Method::GET, ACCESS, None).await;
    assert_eq!(report[0]["last_probe"], music["last_probe"]);
    let (_, report) = issues().await;
    assert_eq!(report["items"][0]["library"], "audiobooks");
    assert_eq!(report["items"][0]["kind"], "conflict", "{report}");
    let (code, data) = compare().await;
    assert_eq!(code, 200, "{data}");
    assert_eq!(
        data["differences"],
        json!([{"pointer":"/audiobook/year","database":1970,"file":1984}])
    );
    assert_eq!(
        send_json(&app, &user, Method::GET, &comparison, None)
            .await
            .0,
        403
    );
    fs::write(&file, external.to_string().replace("1984", "1985")).unwrap();
    assert_eq!(
        choose(json!({"revision":data["revision"],"action":"database"}))
            .await
            .0,
        409
    );
    let (_, data) = compare().await;
    let decision =
        json!({"revision":data["revision"],"action":"fields","fields":{"/audiobook/year":"file"}});
    assert_eq!(choose(decision).await.0, 204, "{data}");
    let bytes = fs::read(&file).unwrap();
    let doc = melodico_core::collection::read_audiobook(&bytes).unwrap();
    assert_eq!(doc["audiobook"]["year"]["value"], 1985);
    assert_eq!(issues().await.1["open"], 0);
    fs::remove_file(&file).unwrap();
    let (_, data) = compare().await;
    assert_eq!(data["issue"], "missing");
    assert_eq!(
        choose(json!({"revision":data["revision"],"action":"keep_database"}))
            .await
            .0,
        204
    );
    assert!(!file.exists());
    assert!(compare().await.1["issue"].is_null());
    sqlx::query("UPDATE users SET lib_audiobooks=0 WHERE id=?")
        .bind(uid)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(compare().await.0, 403);
    assert_eq!(check(CHECK).await.0, 403);
    assert_eq!(server.received_requests().await.unwrap().len(), calls);
    app.stop().await;
}

#[tokio::test]
async fn revoking_access_while_a_book_is_locked_stops_the_export_before_writing() {
    let server = MockServer::start().await;
    let (app, uid, admin, _) = setup(&server).await;
    let (_, other) = app.user("bea", "admin").await;
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    let file = root.join("Northern Tales 2/melodico.json");
    let guard = melodico_scanner::book_sync::GATE.lock().await;
    let payload = json!({"storage":{"audiobooks":{"metadata":"album"}},"export_existing":true});
    assert_eq!(
        send_json(&app, &admin, Method::PUT, SETTINGS, Some(payload))
            .await
            .0,
        200
    );
    sqlx::query("UPDATE users SET lib_audiobooks=0 WHERE id=?")
        .bind(uid)
        .execute(app.db.write())
        .await
        .unwrap();
    drop(guard);
    let status = wait(&app, &other).await;
    assert_eq!(status["state"], "failed", "{status}");
    assert_eq!(status["written"], 0);
    assert!(!file.exists());
    let control = json!({"action":"resume","job_id":status["id"]});
    let change = |destination| {
        send_json(
            &app,
            &other,
            Method::PUT,
            SETTINGS,
            Some(json!({"storage":{"audiobooks":{"metadata":destination}}})),
        )
    };
    assert_eq!(change("data").await.0, 200);
    assert_eq!(change("album").await.0, 200);
    assert_eq!(
        send_json(&app, &other, Method::POST, TRANSFER, Some(control))
            .await
            .0,
        204
    );
    let report = wait(&app, &other).await;
    assert_eq!(report["state"], "done");
    assert_eq!(report["kept"], report["total"]);
    assert!(!file.exists());
    app.stop().await;
}

#[tokio::test]
async fn only_the_failed_book_is_probed_and_retried_after_repair() {
    let server = MockServer::start().await;
    let (app, _, admin, id) = setup(&server).await;
    let folder = app
        .state
        .audiobooks_dir
        .as_ref()
        .unwrap()
        .join("Northern Tales 2");
    let file = folder.join("melodico.json");
    let cover = folder.join("cover.jpg");
    settings::save(
        &app.db,
        &[
            Category::AudiobookMetadata.setting(Destination::Album),
            Category::AudiobookCovers.setting(Destination::Album),
        ],
    )
    .await
    .unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    post(
        &app,
        &admin,
        "import",
        id,
        json!({"work_id":"OL1W","edition_id":"OL2M","use_cover":true}),
        200,
    )
    .await;
    assert!(!file.exists() && !cover.exists());
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    let request = |action| {
        send_json(
            &app,
            &admin,
            Method::POST,
            CHECK,
            Some(json!({"action":action})),
        )
    };
    let (_, select) = request("select").await;
    assert_eq!(select["saves"]["pending"], 2, "{select}");
    assert_eq!(select["last_probe"]["folders_checked"], 0);
    assert!(!file.exists() && !cover.exists());
    let (_, report) = request("recheck").await;
    assert_eq!(report["last_probe"]["folders_checked"], 1, "{report}");
    assert_eq!(report["retried"]["done"], 2);
    assert_eq!(report["affected_works"], 0);
    assert_eq!(fs::read(&cover).unwrap(), jpeg());
    let doc = melodico_core::collection::read_audiobook(&fs::read(file).unwrap()).unwrap();
    assert_eq!(doc["cover"]["path"], "cover.jpg");
    assert_eq!(
        request("recheck").await.1["last_probe"]["folders_checked"],
        0
    );
    app.stop().await;
}

#[tokio::test]
async fn export_skips_missing_book_archives_and_preserves_a_custom_reference() {
    let server = MockServer::start().await;
    let (app, _, admin, id) = setup(&server).await;
    let folder = app
        .state
        .audiobooks_dir
        .as_ref()
        .unwrap()
        .join("Northern Tales 2");
    let file = folder.join("melodico.json");
    let input = json!({"work_id":"OL1W","edition_id":"OL2M","use_cover":true});
    post(&app, &admin, "import", id, input, 200).await;
    let doc = json!({"format":"melodico","schemaVersion":1,"type":"audiobook","audiobook":{"updatedAt":"2025-03-15T12:00:00Z"},
        "cover":{"path":"private.jpg","updatedAt":"2025-03-15T12:00:00Z"}});
    fs::write(
        &file,
        melodico_core::collection::encode_audiobook(&doc).unwrap(),
    )
    .unwrap();
    let payload = json!({"audiobooks":{"covers":"album"}});
    let preview = || send_json(&app, &admin, Method::POST, PREVIEW, Some(payload.clone()));
    assert_eq!(preview().await.1[0]["counts"]["conflicts"], 1);
    fs::remove_file(app.data_dir().join("openlibrary/covers/4.jpg")).unwrap();
    assert_eq!(preview().await.1[0]["counts"]["missing"], 1);
    let export = json!({"storage":payload,"export_existing":true});
    assert_eq!(
        send_json(&app, &admin, Method::PUT, SETTINGS, Some(export))
            .await
            .0,
        409
    );
    assert!(!folder.join("cover.jpg").exists());
    app.stop().await;
}

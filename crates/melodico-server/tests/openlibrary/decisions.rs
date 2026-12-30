use super::{portable::scan, storage::setup, *};
use common::{TestApp, http::send_json};
use melodico_core::{audiobooks, collection, jobs::Trigger};
use melodico_scanner::book_sync;
use reqwest::{Client, Method};
use std::fs;

async fn state(app: &TestApp, id: i64) -> book_sync::State {
    book_sync::load(app.db.read().acquire().await.unwrap().as_mut(), id)
        .await
        .unwrap()
        .unwrap()
}

async fn decide(app: &TestApp, admin: &Client, id: i64, action: &str) {
    let path = format!("/api/admin/library/audiobooks/{id}/comparison");
    let (status, report) = send_json(app, admin, Method::GET, &path, None).await;
    assert_eq!(status, 200, "{report}");
    let payload = json!({"revision":report["revision"],"action":action});
    let (status, result) = send_json(app, admin, Method::POST, &path, Some(payload)).await;
    assert_eq!(status, 204, "{result} {report}");
}

#[tokio::test]
async fn restore_tags_immediately_restores_chapters_and_the_original_file_order() {
    let server = MockServer::start().await;
    let (app, uid, admin, one) = setup(&server).await;
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    let many = sqlx::query_scalar("SELECT id FROM audiobooks WHERE title='The Open Road'")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    let single = root.join("Northern Tales 2/melodico.json");
    let multi = root.join("The Open Road/melodico.json");
    let mut first = state(&app, one).await.visible;
    let mut second = state(&app, many).await.visible;
    let original = audiobooks::detail(&app.db, uid, one).await.unwrap();
    let original_many = audiobooks::detail(&app.db, uid, many).await.unwrap();
    first["files"][0]["chapters"][0]["title"] =
        json!({"source":"manual","value":"External chapter"});
    first["files"][0]["chapters"][0]["endMs"] = json!(800);
    first["files"][0]["chapters"][1]["startMs"] = json!(800);
    first["files"][0]["chapters"][1]["fileOffsetMs"] = json!(800);
    let list = second["files"].as_array_mut().unwrap();
    list.reverse();
    for file in list {
        file.as_object_mut().unwrap().remove("chapters");
    }
    fs::write(&single, collection::encode_audiobook(&first).unwrap()).unwrap();
    fs::write(&multi, collection::encode_audiobook(&second).unwrap()).unwrap();
    scan(&app, Trigger::Watcher).await;
    let changed = audiobooks::detail(&app.db, uid, one).await.unwrap();
    assert_eq!(changed.chapters[0].title, "External chapter");
    assert_eq!(changed.chapters[1].start_ms, 800);
    assert_ne!(
        audiobooks::detail(&app.db, uid, many).await.unwrap().files[0].name,
        original_many.files[0].name
    );
    fs::remove_file(single).unwrap();
    fs::remove_file(multi).unwrap();
    scan(&app, Trigger::Watcher).await;
    for id in [one, many] {
        decide(&app, &admin, id, "restore_tags").await;
    }
    for rescan in [false, true] {
        if rescan {
            scan(&app, Trigger::Watcher).await;
        }
        for (id, prior) in [(one, &original), (many, &original_many)] {
            let restored = audiobooks::detail(&app.db, uid, id).await.unwrap();
            assert_eq!(json!(restored.chapters), json!(prior.chapters));
            assert_eq!(json!(restored.files), json!(prior.files));
        }
    }
    app.stop().await;
}

async fn write_to_folder(app: &TestApp) {
    use melodico_core::settings::{
        self,
        storage::{Category, Destination},
    };
    settings::save(
        &app.db,
        &[Category::AudiobookMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_disputed_year_does_not_replace_an_external_chapter_list() {
    check_external_chapter(true).await;
}

#[tokio::test]
async fn comparison_before_a_scan_recognizes_manually_changed_chapter_titles() {
    check_external_chapter(false).await;
}

async fn check_external_chapter(scan_first: bool) {
    use std::os::unix::fs::PermissionsExt;
    let server = MockServer::start().await;
    let (app, uid, admin, id) = setup(&server).await;
    let folder = app
        .state
        .audiobooks_dir
        .as_ref()
        .unwrap()
        .join("Northern Tales 2");
    let file = folder.join("melodico.json");
    let mut doc = state(&app, id).await.visible;
    doc["audiobook"]["year"] = json!({"source":"tags","value":1960});
    fs::write(&file, collection::encode_audiobook(&doc).unwrap()).unwrap();
    scan(&app, Trigger::Watcher).await;
    write_to_folder(&app).await;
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
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(state(&app, id).await.pending);
    doc["audiobook"]["year"] = json!({"source":"manual","value":1985});
    doc["files"][0]["chapters"][0]["title"]["value"] = json!("First external chapter");
    fs::write(&file, collection::encode_audiobook(&doc).unwrap()).unwrap();
    if scan_first {
        scan(&app, Trigger::Watcher).await;
        assert!(!state(&app, id).await.conflicts.is_empty());
    }
    decide(&app, &admin, id, "file").await;
    let saved = collection::read_audiobook(&fs::read(file).unwrap()).unwrap();
    assert_eq!(saved["audiobook"]["year"]["value"], 1985);
    assert_eq!(
        saved["files"][0]["chapters"][0]["title"],
        json!({"source":"manual","value":"First external chapter"})
    );
    let detail = audiobooks::detail(&app.db, uid, id).await.unwrap();
    assert_eq!(detail.chapters[0].title, "First external chapter");
    app.stop().await;
}

#[tokio::test]
async fn renaming_a_recording_does_not_recreate_an_acknowledged_deletion() {
    let server = MockServer::start().await;
    let (app, _, admin, id) = setup(&server).await;
    let folder = app
        .state
        .audiobooks_dir
        .as_ref()
        .unwrap()
        .join("Northern Tales 2");
    let file = folder.join("melodico.json");
    let data = state(&app, id).await.visible;
    fs::write(&file, collection::encode_audiobook(&data).unwrap()).unwrap();
    scan(&app, Trigger::Watcher).await;
    write_to_folder(&app).await;
    fs::remove_file(&file).unwrap();
    decide(&app, &admin, id, "keep_database").await;
    fs::rename(
        folder.join("The Lighthouse.m4b"),
        folder.join("renamed.m4b"),
    )
    .unwrap();
    scan(&app, Trigger::Watcher).await;
    scan(&app, Trigger::Schedule).await;
    let current = state(&app, id).await;
    assert_eq!(current.visible["files"][0]["path"], "renamed.m4b");
    assert!(!current.pending);
    assert!(!file.exists());
    post(
        &app,
        &admin,
        "import",
        id,
        json!({"work_id":"OL1W","edition_id":"OL2M","use_cover":false}),
        200,
    )
    .await;
    assert!(file.exists());
    app.stop().await;
}

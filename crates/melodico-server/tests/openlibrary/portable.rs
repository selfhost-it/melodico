use super::*;
use common::{TestApp, http::send_json};
use melodico_core::{
    jobs::Trigger,
    settings::{
        self,
        storage::{Category, Destination},
    },
};
use reqwest::Method;
use std::{fs, time::Duration};

pub(super) async fn scan(app: &TestApp, trigger: Trigger) {
    let id = app
        .jobs
        .start_with("scan", trigger, json!({"audiobooks":true}))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            let (state, error) = sqlx::query_as::<_, (String, Option<String>)>(
                "SELECT state,error FROM jobs WHERE id=?",
            )
            .bind(id)
            .fetch_one(app.db.read())
            .await
            .unwrap();
            if state != "running" {
                assert_eq!(state, "done", "{error:?}");
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn import_refresh_and_undo_preserve_external_edits_and_never_change_audio() {
    let s = MockServer::start().await;
    catalog(&s).await;
    let app = TestApp::start_openlibrary(s.uri().parse().unwrap()).await;
    let (_, admin) = app.user("ada", "admin").await;
    let (_, user) = app.user("bea", "user").await;
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    synthlib::audiobooks::build(root).unwrap();
    let folder = root.join("Northern Tales 2");
    let audio = folder.join("The Lighthouse.m4b");
    let original = fs::read(&audio).unwrap();
    let cover = folder.join("cover.jpg");
    let doc = folder.join("melodico.json");
    scan(&app, Trigger::Watcher).await;
    let id = sqlx::query_scalar("SELECT id FROM audiobooks WHERE title='The Lighthouse'")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    settings::save(
        &app.db,
        &[
            Category::AudiobookMetadata.setting(Destination::Album),
            Category::AudiobookCovers.setting(Destination::Album),
        ],
    )
    .await
    .unwrap();
    let mut body = json!({"work_id":"OL1W","edition_id":"OL2M","use_cover":true});
    let initial = post(&app, &admin, "import", id, body.clone(), 200).await;
    let read = || melodico_core::collection::read_audiobook(&fs::read(&doc).unwrap()).unwrap();
    let mut data = read();
    assert_eq!(data["audiobook"]["openLibraryEdition"]["value"], "OL2M");
    assert_eq!(data["audiobook"]["languages"]["value"], json!(["ita"]));
    assert_eq!(data["audiobook"]["year"]["source"], "openlibrary");
    assert_eq!(data["files"][0]["chapters"].as_array().unwrap().len(), 24);
    assert_eq!(data["cover"]["path"], "cover.jpg");
    let stamp = data["cover"]["updatedAt"].clone();
    assert_eq!(fs::read(&cover).unwrap(), jpeg());
    data["audiobook"]["year"]["value"] = json!(2001);
    fs::write(&doc, data.to_string()).unwrap();
    scan(&app, Trigger::Watcher).await;
    body["refresh"] = json!(true);
    let (_, second) = app.user("cleo", "admin").await;
    let latest = post(&app, &second, "import", id, body, 200).await;
    assert_ne!(initial["revision"], latest["revision"]);
    let data = read();
    assert!(
        !data
            .to_string()
            .contains(latest["revision"].as_str().unwrap())
    );
    assert_eq!(data["cover"]["updatedAt"], stamp);
    assert_eq!(
        data["audiobook"]["year"],
        json!({"source":"manual","value":2001})
    );
    let calls = s.received_requests().await.unwrap().len();
    let endpoint = format!("/api/audiobooks/{id}/openlibrary/import");
    let request = |result: &Value| Some(json!({"revision":result["revision"]}));
    for (actor, applied, expected) in [(&user, &latest, 403), (&admin, &initial, 409)] {
        let (status, _) = send_json(&app, actor, Method::DELETE, &endpoint, request(applied)).await;
        assert_eq!(status, expected);
        assert_eq!(read(), data);
        assert_eq!(fs::read(&cover).unwrap(), jpeg());
        let published: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM audiobook_imports i JOIN audiobooks b ON b.id=i.book_id
            WHERE i.book_id=? AND json_extract(b.override_values,'$.cover_hash') IS NOT NULL)",
        )
        .bind(id)
        .fetch_one(app.db.read())
        .await
        .unwrap();
        assert!(published);
    }
    for expected in [204, 409] {
        let (status, _) =
            send_json(&app, &second, Method::DELETE, &endpoint, request(&latest)).await;
        assert_eq!(status, expected);
    }
    assert!(!cover.exists());
    let data = read();
    assert!(data["audiobook"]["openLibraryEdition"].is_null());
    assert_eq!(data["audiobook"]["year"]["value"], 2001);
    assert_eq!(data["audiobook"]["authors"]["value"], json!(["Ada North"]));
    assert_eq!(fs::read(&audio).unwrap(), original);
    assert_eq!(s.received_requests().await.unwrap().len(), calls);
    app.stop().await;
}

#[tokio::test]
async fn read_only_save_retries_nightly_without_overwriting_a_personal_picture() {
    use std::os::unix::fs::PermissionsExt;
    let s = MockServer::start().await;
    catalog(&s).await;
    let app = TestApp::start_openlibrary(s.uri().parse().unwrap()).await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    synthlib::audiobooks::build(root).unwrap();
    let folder = root.join("Northern Tales 2");
    let picture = folder.join("cover.jpg");
    synthlib::image::write("#1199cc", &picture).unwrap();
    let bytes = fs::read(&picture).unwrap();
    scan(&app, Trigger::Watcher).await;
    let id = sqlx::query_scalar("SELECT id FROM audiobooks WHERE title='The Lighthouse'")
        .fetch_one(app.db.read())
        .await
        .unwrap();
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
    let body = json!({"work_id":"OL1W","edition_id":"OL2M","use_cover":true});
    post(&app, &admin, "import", id, body, 200).await;
    let calls = s.received_requests().await.unwrap().len();
    let target = folder.join("melodico.json");
    assert!(!target.exists());
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    scan(&app, Trigger::Schedule).await;
    let data = melodico_core::collection::read_audiobook(&fs::read(&target).unwrap()).unwrap();
    assert_eq!(data["audiobook"]["year"]["value"], 1970);
    assert_eq!(fs::read(&picture).unwrap(), bytes);
    assert_eq!(s.received_requests().await.unwrap().len(), calls);
    let state = || async {
        melodico_scanner::book_sync::load(app.db.read().acquire().await.unwrap().as_mut(), id)
            .await
            .unwrap()
            .unwrap()
            .cover
    };
    let conflict = state().await;
    assert!(conflict.conflict && conflict.managed.is_none());
    post(
        &app,
        &admin,
        "import",
        id,
        json!({"work_id":"OL1W","edition_id":"OL2M","use_cover":false,"refresh":true}),
        200,
    )
    .await;
    let cleared = state().await;
    assert!(!cleared.conflict && !cleared.pending);
    assert_eq!(fs::read(&picture).unwrap(), bytes);
    app.stop().await;
}

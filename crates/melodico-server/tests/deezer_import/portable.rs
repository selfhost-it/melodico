#[path = "portable/conflict.rs"]
mod conflict;
#[path = "portable/recovery.rs"]
mod recovery;
#[path = "portable/retry.rs"]
mod retry;
use super::*;
use melodico_core::{
    collection,
    settings::{
        self,
        storage::{Category, Destination},
    },
};
use melodico_scanner::portable;

async fn destination(app: &TestApp, destination: Destination) {
    settings::save(&app.db, &[Category::MusicMetadata.setting(destination)])
        .await
        .unwrap();
}

async fn state(app: &TestApp, id: i64) -> portable::State {
    portable::load(app.db.read().acquire().await.unwrap().as_mut(), id)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn only_the_confirmed_fields_and_local_tags_reach_the_album() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("anna", "admin").await;
    let audio = hashes(&app);
    let path = app.music_dir().join(DIR).join(collection::FILE_NAME);
    let url = format!("/api/albums/{id}/deezer/import");
    let mut body = import_body(&app, &admin, id).await;
    body["mapping"][1]["deezer_track_id"] = Value::Null;
    body["use_cover"] = json!(false);
    assert!(!path.exists());
    assert_eq!(post(&app, &admin, &url, &body).await.0, 200);
    assert!(!path.exists());
    assert!(!state(&app, id).await.pending);
    destination(&app, Destination::Album).await;
    assert!(!path.exists());
    assert_eq!(post(&app, &admin, &url, &body).await.0, 200);
    let stored = state(&app, id).await;
    assert!(!stored.pending, "{:?} {:?}", stored.issue, stored.detail);
    let bytes = std::fs::read(&path).unwrap();
    let doc = collection::read_album(&bytes).unwrap();
    assert_eq!(doc, stored.file);
    assert_eq!(
        doc["album"]["year"],
        json!({"source":"deezer","value":2021})
    );
    assert_eq!(doc["tracks"][0]["deezerId"]["value"], 10);
    assert_eq!(
        doc["tracks"][0]["guests"],
        json!({"source":"tags","value":["Ada Nox"]})
    );
    assert!(doc["tracks"][1]["deezerId"].is_null());
    assert_eq!(
        doc["tracks"][1]["title"],
        json!({"source":"tags","value":"Ember"})
    );
    assert_eq!(doc["tracks"][1]["path"], FILES[1].0);
    assert!(!doc.to_string().contains("Mira Sol"));
    assert!(doc["cover"].is_null());
    assert_eq!(audio, hashes(&app));
}

async fn rescan(app: &TestApp) {
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
}

async fn setup() -> (
    TestApp,
    i64,
    reqwest::Client,
    std::path::PathBuf,
    Value,
    MockServer,
) {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("anna", "admin").await;
    let path = app.music_dir().join(DIR).join(collection::FILE_NAME);
    destination(&app, Destination::Album).await;
    let mut body = import_body(&app, &admin, id).await;
    body["use_cover"] = json!(false);
    assert_eq!(
        post(
            &app,
            &admin,
            &format!("/api/albums/{id}/deezer/import"),
            &body
        )
        .await
        .0,
        200
    );
    (app, id, admin, path, body, server)
}

async fn compare(app: &TestApp, admin: &reqwest::Client, id: i64) -> Value {
    let response = admin
        .get(app.url(&format!("/api/admin/library/albums/{id}/comparison")))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

#[tokio::test]
async fn removal_requires_a_decision_and_a_reappearing_file_is_protected() {
    for action in ["recreate", "keep_database", "restore_tags"] {
        let (app, id, admin, path, body, _server) = setup().await;
        let endpoint = format!("/api/admin/library/albums/{id}/comparison");
        let before = hashes(&app);
        let document = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        rescan(&app).await;
        let view = compare(&app, &admin, id).await;
        assert_eq!(view["issue"], "missing");
        let request = json!({"action":action,"revision":view["revision"]});
        assert!(!path.exists());
        if action == "recreate" {
            std::fs::write(&path, &document).unwrap();
            assert_eq!(post(&app, &admin, &endpoint, &request).await.0, 409);
            assert_eq!(std::fs::read(&path).unwrap(), document);
            std::fs::remove_file(&path).unwrap();
        }
        let view = compare(&app, &admin, id).await;
        let request = json!({"action":action,"revision":view["revision"]});
        assert_eq!(post(&app, &admin, &endpoint, &request).await.0, 204);
        rescan(&app).await;
        assert_eq!(path.exists(), action == "recreate");
        let shown = album(&app, &admin, id).await;
        assert_eq!(
            shown["year"],
            if action == "restore_tags" { 2019 } else { 2021 }
        );
        assert!(state(&app, id).await.issue.is_none());
        assert_eq!(hashes(&app), before);
        if action == "keep_database" {
            assert_eq!(
                post(
                    &app,
                    &admin,
                    &format!("/api/albums/{id}/deezer/import"),
                    &body
                )
                .await
                .0,
                200
            );
            assert!(path.exists());
        }
    }
}

#[tokio::test]
async fn local_changes_survive_an_external_edit_and_only_the_chosen_fields_win() {
    for mode in [Destination::Album, Destination::Data] {
        let (app, id, admin, path, mut body, _server) = setup().await;
        let endpoint = format!("/api/admin/library/albums/{id}/comparison");
        let mut external = state(&app, id).await.file;
        destination(&app, Destination::Data).await;
        body["revision"] = edition_body(&app, &admin, id, 4).await["revision"].take();
        body["deezer_album_id"] = json!(4);
        assert_eq!(
            post(
                &app,
                &admin,
                &format!("/api/albums/{id}/deezer/import"),
                &body
            )
            .await
            .0,
            200
        );
        destination(&app, mode).await;
        external["album"]["year"]["value"] = json!(1999);
        external["album"]["genres"]["value"] = json!(["Ambient"]);
        let edited = collection::encode_album(&external).unwrap();
        std::fs::write(&path, &edited).unwrap();
        let view = compare(&app, &admin, id).await;
        assert_eq!(view["differences"].as_array().unwrap().len(), 2, "{view}");
        assert_eq!(album(&app, &admin, id).await["year"], 2025);
        let url = format!("/api/albums/{id}/deezer");
        assert_eq!(
            post(&app, &admin, &format!("{url}/restore"), &json!({}))
                .await
                .0,
            409
        );
        assert_eq!(
            post(&app, &admin, &format!("{url}/import"), &body).await.0,
            409
        );
        assert_eq!(album(&app, &admin, id).await["year"], 2025);
        let request = json!({"action":"fields","revision":view["revision"],"fields":{"/album/year":"database","/album/genres":"file"}});
        assert_eq!(post(&app, &admin, &endpoint, &request).await.0, 204);
        rescan(&app).await;
        let current = album(&app, &admin, id).await;
        assert_eq!(current["year"], 2025);
        assert_eq!(current["genres"][0]["name"], "Ambient");
        assert_eq!(
            std::fs::read(&path).unwrap() == edited,
            mode == Destination::Data
        );
        assert_eq!(state(&app, id).await.conflicts, Vec::<String>::new());
        assert_eq!(
            state(&app, id).await.visible["album"]["genres"]["source"],
            "manual"
        );
    }
}

#[tokio::test]
async fn stale_comparison_or_non_admin_cannot_publish_a_resolution() {
    let (app, id, admin, path, mut body, _server) = setup().await;
    let endpoint = format!("/api/admin/library/albums/{id}/comparison");
    let (_, listener) = app.user("listener", "user").await;
    destination(&app, Destination::Data).await;
    let mut external = state(&app, id).await.file;
    body["revision"] = edition_body(&app, &admin, id, 4).await["revision"].take();
    body["deezer_album_id"] = json!(4);
    assert_eq!(
        post(
            &app,
            &admin,
            &format!("/api/albums/{id}/deezer/import"),
            &body
        )
        .await
        .0,
        200
    );
    destination(&app, Destination::Album).await;
    external["album"]["year"]["value"] = json!(1999);
    std::fs::write(&path, collection::encode_album(&external).unwrap()).unwrap();
    let view = compare(&app, &admin, id).await;
    let decision = json!({"action":"file","revision":view["revision"]});
    assert_eq!(
        listener
            .get(app.url(&endpoint))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(post(&app, &listener, &endpoint, &decision).await.0, 403);
    external["album"]["year"]["value"] = json!(1989);
    let latest = collection::encode_album(&external).unwrap();
    std::fs::write(&path, &latest).unwrap();
    assert_eq!(post(&app, &admin, &endpoint, &decision).await.0, 409);
    assert_eq!(std::fs::read(&path).unwrap(), latest);
    assert_eq!(album(&app, &admin, id).await["year"], 2025);
    assert_eq!(
        compare(&app, &admin, id).await["differences"][0]["file"],
        1989
    );
}

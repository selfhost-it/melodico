use super::*;
use melodico_core::settings::{
    self,
    storage::{Category, Destination},
};
use melodico_scanner::{covers::portable, sync};
use std::fs;

async fn setup() -> (MockServer, TestApp, i64, reqwest::Client, String) {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, client) = app.user("anna", "admin").await;
    (server, app, id, client, format!("/api/albums/{id}/deezer"))
}

async fn destination(app: &TestApp, images: Destination, metadata: Destination) {
    settings::save(
        &app.db,
        &[
            Category::MusicCovers.setting(images),
            Category::MusicMetadata.setting(metadata),
        ],
    )
    .await
    .unwrap();
}

async fn state(app: &TestApp, id: i64) -> melodico_scanner::portable::State {
    melodico_scanner::portable::load(app.db.read().acquire().await.unwrap().as_mut(), id)
        .await
        .unwrap()
        .unwrap()
}

async fn scan(app: &TestApp) {
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
}

#[tokio::test]
async fn existing_images_are_not_managed_and_an_old_delegation_is_ineffective() {
    let (_server, app, id, admin, url) = setup().await;
    let path = app.music_dir().join(DIR).join("cover.jpg");
    let own = fs::read(&path).unwrap();
    let audio = hashes(&app);
    let baseline = album(&app, &admin, id).await;
    let (uid, user) = app.user("former", "user").await;
    sqlx::query(r#"UPDATE users SET perm_overrides='{"edit_metadata":true}' WHERE id=?"#)
        .bind(uid)
        .execute(app.db.write())
        .await
        .unwrap();
    let body = import_body(&app, &admin, id).await;
    for target in [Destination::Data, Destination::Album] {
        destination(&app, target, Destination::Data).await;
        for method in ["import", "restore"] {
            assert_eq!(
                post(&app, &user, &format!("{url}/{method}"), &body).await.0,
                403
            );
        }
        assert_eq!(
            album(&app, &admin, id).await["cover_hash"],
            baseline["cover_hash"]
        );
        assert_eq!(
            post(&app, &admin, &format!("{url}/import"), &body).await.0,
            200
        );
        let publication = state(&app, id).await.cover;
        assert_eq!(publication.conflict, target == Destination::Album);
        assert_ne!(
            album(&app, &admin, id).await["cover_hash"],
            baseline["cover_hash"]
        );
        assert_eq!(fs::read(&path).unwrap(), own);
        assert_eq!(
            post(&app, &admin, &format!("{url}/restore"), &json!({}))
                .await
                .0,
            204
        );
        assert_eq!(fs::read(&path).unwrap(), own);
        assert_eq!(audio, hashes(&app));
        assert!(!state(&app, id).await.cover.pending);
    }
}

#[tokio::test]
async fn only_a_managed_cover_changes_and_undo_restores_the_original_choice() {
    let (_server, app, id, admin, url) = setup().await;
    let dir = app.music_dir().join(DIR);
    fs::rename(dir.join("cover.jpg"), dir.join("folder.jpg")).unwrap();
    fs::write(dir.join("front.jpg"), b"broken").unwrap();
    fs::write(dir.join("artist.jpg"), jpeg([99, 99, 99])).unwrap();
    let portrait = json!({"path":"artist.jpg","updatedAt":"2020-03-01T00:00:00Z"});
    let document = json!({"format":"melodico","schemaVersion":2,"type":"album",
                          "album":{},"artist":{"photo":portrait}});
    fs::write(dir.join("melodico.json"), document.to_string()).unwrap();
    // Trigger a scan of the new document as well as the folder image.
    let track = dir.join(FILES[0].0);
    let time = fs::metadata(&track).unwrap().modified().unwrap();
    fs::File::options()
        .write(true)
        .open(track)
        .unwrap()
        .set_modified(time + std::time::Duration::from_secs(5))
        .unwrap();
    scan(&app).await;
    let baseline = album(&app, &admin, id).await;
    let body = import_body(&app, &admin, id).await;
    let import = format!("{url}/import");
    destination(&app, Destination::Album, Destination::Album).await;
    assert_eq!(post(&app, &admin, &import, &body).await.0, 200);
    let before = state(&app, id).await.file;
    assert_eq!(before["cover"]["path"], "cover.jpg");
    assert!(before["cover"]["updatedAt"].is_string());
    assert_eq!(
        fs::read(dir.join("cover.jpg")).unwrap(),
        jpeg([200, 40, 40])
    );
    scan(&app).await;
    assert_eq!(post(&app, &admin, &import, &body).await.0, 200);
    let after = state(&app, id).await.file;
    assert_eq!(before["cover"], after["cover"]);
    assert_eq!(before["album"]["updatedAt"], after["album"]["updatedAt"]);
    let replacement = jpeg([200, 201, 202]);
    fs::write(app.data_dir().join("deezer/covers/2.jpg"), &replacement).unwrap();
    assert_eq!(post(&app, &admin, &import, &body).await.0, 200);
    let changed = state(&app, id).await.file;
    assert_ne!(before["cover"]["updatedAt"], changed["cover"]["updatedAt"]);
    assert_eq!(before["album"]["updatedAt"], changed["album"]["updatedAt"]);
    assert_eq!(changed["artist"]["photo"], portrait);
    assert_eq!(fs::read(dir.join("cover.jpg")).unwrap(), replacement);
    scan(&app).await;
    assert_eq!(state(&app, id).await.visible["cover"], changed["cover"]);
    assert_eq!(
        post(&app, &admin, &format!("{url}/restore"), &json!({}))
            .await
            .0,
        204
    );
    assert!(!dir.join("cover.jpg").exists());
    assert_eq!(
        fs::read(dir.join("folder.jpg")).unwrap(),
        jpeg([40, 200, 40])
    );
    assert_eq!(fs::read(dir.join("front.jpg")).unwrap(), b"broken");
    assert_eq!(
        fs::read(dir.join("artist.jpg")).unwrap(),
        jpeg([99, 99, 99])
    );
    assert!(state(&app, id).await.file["cover"].is_null());
    assert_eq!(
        album(&app, &admin, id).await["cover_hash"],
        baseline["cover_hash"]
    );
}

#[tokio::test]
async fn retry_uses_only_the_archive_and_checks_the_destination_and_baseline() {
    let (_server, app, id, admin, url) = setup().await;
    let dir = app.music_dir().join(DIR);
    let path = dir.join("cover.jpg");
    fs::remove_file(&path).unwrap();
    let body = import_body(&app, &admin, id).await;
    let import = format!("{url}/import");
    let retry = || async {
        let _guard = sync::lock(id).await;
        portable::flush(&app.db, &app.music_dir(), id, app.data_dir())
            .await
            .unwrap()
    };
    for target in [Destination::Data, Destination::Album] {
        destination(&app, Destination::Album, Destination::Data).await;
        let offline = app.data_dir().join("offline");
        fs::rename(&dir, &offline).unwrap();
        assert_eq!(post(&app, &admin, &import, &body).await.0, 200);
        let publication = state(&app, id).await.cover;
        assert!(publication.failure.is_some());
        assert_eq!(portable::pending(&app.db).await.unwrap(), [id]);
        let hash = melodico_scanner::covers::hash(&jpeg([200, 40, 40]));
        assert_eq!(album(&app, &admin, id).await["cover_hash"], hash);
        fs::rename(&offline, &dir).unwrap();
        destination(&app, target, Destination::Data).await;
        assert_eq!(retry().await, None);
        assert_eq!(path.exists(), target == Destination::Album);
        assert!(!dir.join("melodico.json").exists());
        assert_eq!(portable::pending(&app.db).await.unwrap(), Vec::<i64>::new());
    }
    assert_eq!(fs::read(&path).unwrap(), jpeg([200, 40, 40]));
    fs::write(&path, b"personal").unwrap();
    assert_eq!(post(&app, &admin, &import, &body).await.0, 200);
    assert!(state(&app, id).await.cover.conflict);
    assert_eq!(fs::read(&path).unwrap(), b"personal");
    assert_eq!(
        post(&app, &admin, &format!("{url}/restore"), &json!({}))
            .await
            .0,
        204
    );
    assert_eq!(fs::read(&path).unwrap(), b"personal");
}

#[path = "covers/offline.rs"]
mod offline;
#[path = "covers/portraits.rs"]
mod portraits;

#[tokio::test]
async fn a_different_portable_reference_blocks_an_image_only_export() {
    let (_server, app, id, admin, url) = setup().await;
    let dir = app.music_dir().join(DIR);
    let image = dir.join("cover.jpg");
    let alternative = dir.join("folder.jpg");
    fs::rename(&image, &alternative).unwrap();
    let personal = fs::read(&alternative).unwrap();
    let document = dir.join("melodico.json");
    let json = json!({"format":"melodico","type":"album","schemaVersion":2,
                      "album":{}, "cover":{"path":"folder.jpg"}})
    .to_string();
    fs::write(&document, &json).unwrap();
    destination(&app, Destination::Album, Destination::Data).await;
    // The document was created externally since the last scan.
    let body = import_body(&app, &admin, id).await;
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    let publication = state(&app, id).await.cover;
    assert!(publication.pending && publication.conflict);
    assert!(!image.exists());
    assert_eq!(fs::read_to_string(&document).unwrap(), json);
    assert_eq!(fs::read(&alternative).unwrap(), personal);
    let hash = melodico_scanner::covers::hash(&jpeg([200, 40, 40]));
    assert_eq!(album(&app, &admin, id).await["cover_hash"], hash);
}

#[tokio::test]
async fn undo_serves_a_valid_alternative_immediately_despite_an_unreadable_candidate() {
    use std::os::unix::fs::symlink;
    let (_server, app, id, admin, url) = setup().await;
    let dir = app.music_dir().join(DIR);
    let managed = dir.join("cover.jpg");
    let alternative = dir.join("folder.jpg");
    fs::rename(&managed, &alternative).unwrap();
    let hash = melodico_scanner::covers::hash(&fs::read(&alternative).unwrap());
    // Links cannot be used as covers. The next candidate is still valid.
    symlink("folder.jpg", dir.join("cover.png")).unwrap();
    destination(&app, Destination::Album, Destination::Data).await;
    let body = import_body(&app, &admin, id).await;
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    scan(&app).await;
    assert!(managed.exists());
    assert_eq!(
        post(&app, &admin, &format!("{url}/restore"), &json!({}))
            .await
            .0,
        204
    );
    assert!(!managed.exists());
    assert!(dir.join("cover.png").is_symlink());
    assert_eq!(album(&app, &admin, id).await["cover_hash"], hash);
    let web = admin
        .get(app.url(&format!("/api/images/album/{id}?size=64&v={hash}")))
        .send()
        .await
        .unwrap();
    assert_eq!(web.status(), 200);
    assert_eq!(web.headers()["content-type"], "image/webp");
}

#[tokio::test]
async fn permission_recheck_recovers_image_and_document_with_one_album_problem() {
    let (_server, app, id, admin, url) = setup().await;
    let dir = app.music_dir().join(DIR);
    fs::remove_file(dir.join("cover.jpg")).unwrap();
    let body = import_body(&app, &admin, id).await;
    destination(&app, Destination::Album, Destination::Album).await;
    let offline = app.data_dir().join("offline");
    fs::rename(&dir, &offline).unwrap();
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    let access = "/api/admin/library/access/music";
    let (_, problem) = post(&app, &admin, access, &json!({"action":"select"})).await;
    assert_eq!(problem["affected_works"], 1, "{problem}");
    fs::rename(&offline, &dir).unwrap();
    let (_, ok) = post(&app, &admin, access, &json!({"action":"recheck"})).await;
    assert_eq!(ok["affected_works"], 0, "{ok}");
    assert_eq!(
        fs::read(dir.join("cover.jpg")).unwrap(),
        jpeg([200, 40, 40])
    );
    let data = melodico_core::collection::read_album(&fs::read(dir.join("melodico.json")).unwrap())
        .unwrap();
    assert!(data["cover"].is_object(), "{data}");
    let publication = state(&app, id).await;
    assert!(!publication.pending && !publication.cover.pending);
}

#[tokio::test]
async fn stale_publication_outcome_cannot_revive_retired_writes() {
    let (_server, app, id, admin, url) = setup().await;
    let dir = app.music_dir().join(DIR);
    fs::remove_file(dir.join("cover.jpg")).unwrap();
    let body = import_body(&app, &admin, id).await;
    destination(&app, Destination::Album, Destination::Album).await;
    fs::rename(&dir, app.data_dir().join("offline")).unwrap();
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    let stale = state(&app, id).await;
    assert!(stale.pending && stale.cover.pending);
    destination(&app, Destination::Data, Destination::Data).await;
    melodico_scanner::portable::save(app.db.write().acquire().await.unwrap().as_mut(), id, &stale)
        .await
        .unwrap();
    destination(&app, Destination::Album, Destination::Album).await;
    let saved = state(&app, id).await;
    assert!(!saved.pending && !saved.cover.pending);
    assert!(saved.failure.is_none() && saved.cover.failure.is_none());
    assert_eq!(saved.visible, stale.visible);
}

#[tokio::test]
async fn an_empty_cover_url_is_a_missing_offer() {
    let (server, app, id, admin, url) = setup().await;
    let album = json!({
        "id": 2, "title": "Night Lines", "artist": {"id": 3, "name": "Synth Quartet"},
        "cover_xl": "", "nb_tracks": 2
    });
    Mock::given(path("/album/2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(album))
        .with_priority(1)
        .mount(&server)
        .await;
    let body = import_body(&app, &admin, id).await;
    let (status, reply) = post(&app, &admin, &format!("{url}/import"), &body).await;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["cover"], false);
    assert!(
        !server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .any(|r| r.url.path().starts_with("/covers/"))
    );
    let text = melodico_core::metrics::metrics().render(&app.db);
    assert!(text.lines().any(|line| line == r#"melodico_enrichment_items_total{kind="cover",result="empty"} 1"#), "{text}");
}

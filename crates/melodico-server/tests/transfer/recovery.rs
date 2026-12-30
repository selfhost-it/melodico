use super::*;
use std::os::unix::fs::PermissionsExt;

#[tokio::test]
async fn scan_a_read_only_copy_on_an_empty_server_including_cached_lyrics() {
    let source = TestApp::start().await;
    music(&source).await;
    let (_, admin) = source.user("ada", "admin").await;
    assert_eq!(start(&source, &admin, all()).await, 200);
    assert_eq!(wait(&source, &admin).await["written"], 5);
    let app = TestApp::start().await;
    let root = app.music_dir();
    let files = [
        "Set/melodico.json",
        "Set/artist.jpg",
        "Set/CD1/01.flac",
        "Set/CD2/01.flac",
        "Set/CD1/01.txt",
    ];
    for name in files {
        let target = root.join(name);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(source.music_dir().join(name), &target).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o444)).unwrap();
    }
    let folders = ["Set/CD1", "Set/CD2", "Set", ""];
    for folder in folders {
        fs::set_permissions(root.join(folder), fs::Permissions::from_mode(0o555)).unwrap();
    }
    melodico_scanner::scan(&app.db, &app.events, &root)
        .await
        .unwrap();
    let (_, client) = app.user("listener", "user").await;
    let tracks: Vec<i64> = sqlx::query_scalar("SELECT id FROM tracks ORDER BY path")
        .fetch_all(app.db.read())
        .await
        .unwrap();
    assert_eq!(tracks.len(), 2);
    let get = |id| format!("/api/tracks/{id}/lyrics");
    let (status, lyrics) = send_json(&app, &client, Method::GET, &get(tracks[0]), None).await;
    assert_eq!(status, 200, "{lyrics}");
    assert_eq!(lyrics["lines"][0]["value"], "Example", "{lyrics}");
    let (_, instrumental) = send_json(&app, &client, Method::GET, &get(tracks[1]), None).await;
    assert_eq!(instrumental["status"], "instrumental", "{instrumental}");
    for name in files {
        assert_eq!(
            fs::read(root.join(name)).unwrap(),
            fs::read(source.music_dir().join(name)).unwrap()
        );
    }
    for folder in folders {
        fs::set_permissions(root.join(folder), fs::Permissions::from_mode(0o755)).unwrap();
    }
    app.stop().await;
    source.stop().await;
}

#[tokio::test]
async fn preview_and_export_do_not_follow_links_to_recordings() {
    let app = TestApp::start().await;
    music(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    let track = root.join("Solo/01.flac");
    let audio = app.data_dir().join("elsewhere.flac");
    fs::rename(&track, &audio).unwrap();
    std::os::unix::fs::symlink(&audio, &track).unwrap();
    let change = json!({"music":{"metadata":"album"}});
    let (_, preview) = send_json(&app, &admin, Method::POST, PREVIEW, Some(change.clone())).await;
    assert_eq!(preview[0]["counts"]["available"], 1);
    assert_eq!(preview[0]["counts"]["denied"], 1);
    assert_eq!(start(&app, &admin, change).await, 200);
    let status = wait(&app, &admin).await;
    assert_eq!(status["written"], 1);
    assert_eq!(status["failed"], 1);
    assert!(!root.join("Solo/melodico.json").exists());
    assert!(root.join("Set/melodico.json").exists());
    app.stop().await;
}

#[tokio::test]
async fn a_personal_lrc_with_identical_bytes_cannot_authorize_a_txt_reference() {
    let app = TestApp::start().await;
    music(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir().join("Set");
    fs::write(root.join("CD1/01.lrc"), "Example\n").unwrap();
    assert_eq!(start(&app, &admin, all()).await, 200);
    let status = wait(&app, &admin).await;
    assert_eq!(status["kept"], 1);
    let bytes = fs::read(root.join("melodico.json")).unwrap();
    let doc = melodico_core::collection::read_album(&bytes).unwrap();
    assert!(doc["tracks"][0]["lyrics"].is_null());
    assert!(!root.join("CD1/01.txt").exists());
    app.stop().await;
}

#[tokio::test]
async fn later_exports_do_not_replace_the_categories_of_an_earlier_retry() {
    let app = TestApp::start().await;
    music(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    fs::rename(root.join("Set"), root.join("Away")).unwrap();
    let first = json!({"music":{"metadata":"album","lyrics":"album"}});
    assert_eq!(start(&app, &admin, first).await, 200);
    assert_eq!(wait(&app, &admin).await["failed"], 2);
    fs::rename(root.join("Away"), root.join("Set")).unwrap();
    assert_eq!(
        start(&app, &admin, json!({"music":{"covers":"album"}})).await,
        200
    );
    assert_eq!(wait(&app, &admin).await["written"], 2);
    melodico_scanner::transfer::retry(&app.db, &root, app.data_dir(), || false)
        .await
        .unwrap();
    let bytes = fs::read(root.join("Set/melodico.json")).unwrap();
    let doc = melodico_core::collection::read_album(&bytes).unwrap();
    assert_eq!(doc["tracks"][0]["lyrics"]["plain"], "CD1/01.txt");
    assert_eq!(doc["tracks"][1]["lyrics"]["instrumental"], true);
    assert!(doc["artist"]["photo"].is_null());
    app.stop().await;
}

#[tokio::test]
async fn the_plan_excludes_missing_artwork_and_recognizes_embedded_lyrics() {
    let app = TestApp::start().await;
    music(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    fs::remove_file(app.data_dir().join("deezer/artists/99.jpg")).unwrap();
    sqlx::query("UPDATE tracks SET file_tags=json_set(file_tags,'$.embedded_lyrics','plain') WHERE path='Solo/01.flac'")
        .execute(app.db.write()).await.unwrap();
    let (_, report) = send_json(&app, &admin, Method::POST, PREVIEW, Some(all())).await;
    assert_eq!(report[1]["counts"]["missing"], 2);
    assert_eq!(report[2]["counts"]["missing"], 0);
    assert_eq!(start(&app, &admin, all()).await, 200);
    let status = wait(&app, &admin).await;
    assert_eq!(status["total"], 3, "{status}");
    assert_eq!(status["failed"], 0);
    app.stop().await;
}

#[tokio::test]
async fn a_full_disk_retry_cannot_publish_metadata_for_a_replaced_recording() {
    use melodico_core::config::media::Reason;
    use melodico_scanner::{portable, sync};
    let app = TestApp::start().await;
    music(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    let body = json!({"storage":{"music":{"metadata":"album"}}});
    assert_eq!(
        send_json(&app, &admin, Method::PUT, SETTINGS, Some(body))
            .await
            .0,
        200
    );
    let mut tx = app.db.begin_write().await.unwrap();
    let (album, path, hash) = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT album_id,path,fingerprint FROM tracks WHERE path='Solo/01.flac'",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let mut state = portable::current(&mut tx, album).await.unwrap();
    state.pending = true;
    state.failure = Some(Reason::OutOfSpace);
    state.export_recordings = Some(vec![(path.clone(), hash)]);
    portable::save(&mut tx, album, &state).await.unwrap();
    tx.commit().await.unwrap();
    fs::rename(root.join(&path), root.join("original")).unwrap();
    fs::copy(root.join("Set/CD2/01.flac"), root.join(&path)).unwrap();
    sync::recovery::retry(&app.db, &root, album).await.unwrap();
    let state = portable::load(app.db.read().acquire().await.unwrap().as_mut(), album)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(state.issue.as_deref(), Some("ambiguous"));
    assert!(!root.join("Solo/melodico.json").exists());
    fs::rename(root.join("original"), root.join(&path)).unwrap();
    sync::recovery::retry(&app.db, &root, album).await.unwrap();
    assert!(root.join("Solo/melodico.json").exists());
    app.stop().await;
}

#[tokio::test]
async fn writing_a_transcript_counts_even_when_the_new_document_is_still_waiting() {
    let app = TestApp::start().await;
    music(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    let body = json!({"storage":{"music":{"lyrics":"album","metadata":"album"}}});
    assert_eq!(
        send_json(&app, &admin, Method::PUT, SETTINGS, Some(body))
            .await
            .0,
        200
    );
    sqlx::query("UPDATE track_lyrics SET pending=1,updated_at='2026-03-16T00:00:00Z',audio_path='Set/CD1/01.flac'
        WHERE track_id=(SELECT id FROM tracks WHERE path='Set/CD1/01.flac')")
        .execute(app.db.write()).await.unwrap();
    let path = root.join("Set");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o555)).unwrap();
    let (status, result) = send_json(
        &app,
        &admin,
        Method::POST,
        "/api/admin/library/access/music",
        Some(json!({"action":"recheck"})),
    )
    .await;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(status, 200, "{result}");
    assert!(path.join("CD1/01.txt").exists());
    assert_eq!(result["retried"]["done"], 1, "{result}");
    assert!(!path.join("melodico.json").exists());
    assert_eq!(result["retried"]["pending"], 1, "{result}");
    app.stop().await;
}

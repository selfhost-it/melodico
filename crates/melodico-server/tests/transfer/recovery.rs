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
    let directory = shared(&source).await;
    let photo = format!("{directory}/artist.jpg");
    let profile = format!("{directory}/artist.json");
    let files = [
        "Set/melodico.json",
        &photo,
        &profile,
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
    let folders = [
        "Set/CD1",
        "Set/CD2",
        "Set",
        &directory,
        ".melodico/artists",
        ".melodico",
        "",
    ];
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
    let expected = melodico_scanner::covers::hash(&fs::read(root.join(&photo)).unwrap());
    let recovered: String = sqlx::query_scalar(
        "SELECT r.image_ref FROM artists r JOIN albums a ON a.album_artist_id=r.id",
    )
    .fetch_one(app.db.read())
    .await
    .unwrap();
    assert_eq!(recovered, format!("local-{expected}"));
    assert_eq!(shared(&app).await, directory);
    assert!(!root.join("Set/artist.jpg").exists());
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
        start(&app, &admin, json!({"music":{"artist_photos":"album"}})).await,
        200
    );
    assert_eq!(wait(&app, &admin).await["written"], 1);
    let directory = root.join(shared(&app).await);
    assert!(directory.join("artist.jpg").exists());
    assert!(!directory.join("artist.json").exists());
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
async fn the_plan_skips_a_missing_portrait_and_recognizes_embedded_lyrics() {
    let app = TestApp::start().await;
    music(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    fs::remove_file(app.data_dir().join("deezer/artists/99.jpg")).unwrap();
    sqlx::query("UPDATE tracks SET file_tags=json_set(file_tags,'$.embedded_lyrics','plain') WHERE path='Solo/01.flac'")
        .execute(app.db.write()).await.unwrap();
    let (_, report) = send_json(&app, &admin, Method::POST, PREVIEW, Some(all())).await;
    assert_eq!(counts(&report, "artist_photos")["missing"], 1);
    assert_eq!(counts(&report, "music_lyrics")["missing"], 0);
    assert_eq!(start(&app, &admin, all()).await, 200);
    let status = wait(&app, &admin).await;
    assert_eq!(status["written"], 4, "{status}");
    assert_eq!(status["kept"], 1);
    assert!(
        !app.music_dir()
            .join(shared(&app).await)
            .join("artist.jpg")
            .exists()
    );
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

#[tokio::test]
async fn transfer_copies_local_portraits_without_the_archive_and_keeps_their_date() {
    let app = TestApp::start().await;
    music(&app).await;
    let root = app.music_dir();
    let source = root.join("Solo/artist.jpg");
    let archive = app.data_dir().join("deezer/artists/99.jpg");
    fs::rename(&archive, &source).unwrap();
    let bytes = fs::read(&source).unwrap();
    let hash = melodico_scanner::covers::hash(&bytes);
    sqlx::query("UPDATE artists SET image_ref=NULL")
        .execute(app.db.write())
        .await
        .unwrap();
    let photo = json!({"path":"artist.jpg","updatedAt":"2021-02-02T00:00:00Z","sha256":hash});
    let doc = json!({"type":"album","format":"melodico","schemaVersion":2,"album":{},"artist":{"photo":photo}});
    fs::write(root.join("Solo/melodico.json"), doc.to_string()).unwrap();
    melodico_scanner::scan(&app.db, &app.events, &root)
        .await
        .unwrap();
    let (_, admin) = app.user("ada", "admin").await;
    assert_eq!(start(&app, &admin, all()).await, 200);
    let status = wait(&app, &admin).await;
    assert_eq!(status["state"], "done", "{status}");
    let central = root.join(shared(&app).await).join("artist.jpg");
    assert_eq!(fs::read(central).unwrap(), bytes);
    assert_eq!(fs::read(&source).unwrap(), bytes);
    assert!(!root.join("Set/artist.jpg").exists());
    let target =
        melodico_core::collection::read_album(&fs::read(root.join("Set/melodico.json")).unwrap())
            .unwrap();
    assert!(target["artist"]["photo"].is_null());
    let date: String =
        sqlx::query_scalar("SELECT photo_updated FROM artist_profiles WHERE photo_hash=?")
            .bind(&hash)
            .fetch_one(app.db.read())
            .await
            .unwrap();
    assert_eq!(photo["updatedAt"], date);
    let managed = sqlx::query_scalar::<_, String>(
        "SELECT managed FROM shared_portraits WHERE managed IS NOT NULL",
    )
    .fetch_all(app.db.read())
    .await
    .unwrap();
    assert_eq!(managed, [hash]);
    assert!(!archive.exists());
    app.stop().await;
}

#[tokio::test]
async fn retry_preserves_a_personal_portrait_and_recognizes_a_manual_repair() {
    let app = TestApp::start().await;
    music(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let folder = app.music_dir().join(shared(&app).await);
    fs::create_dir_all(&folder).unwrap();
    let portrait = folder.join("artist.jpg");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    let body = json!({"music":{"artist_photos":"album"}});
    assert_eq!(start(&app, &admin, body).await, 200);
    let status = wait(&app, &admin).await;
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(status["failed"], 1, "{status}");
    fs::write(&portrait, "Personal portrait").unwrap();
    let check = || {
        send_json(
            &app,
            &admin,
            Method::POST,
            "/api/admin/library/access/music",
            Some(json!({"action":"recheck"})),
        )
    };
    let (status, report) = check().await;
    assert_eq!(status, 200, "{report}");
    assert_eq!(report["saves"]["pending"], 0);
    assert_eq!(report["saves"]["conflicts"], 1);
    assert_eq!(fs::read_to_string(&portrait).unwrap(), "Personal portrait");
    fs::remove_file(&portrait).unwrap();
    assert_eq!(check().await.1["saves"]["conflicts"], 1);
    assert!(!portrait.exists());
    fs::copy(app.data_dir().join("deezer/artists/99.jpg"), &portrait).unwrap();
    let stamp = fs::metadata(&portrait).unwrap().modified().unwrap();
    assert_eq!(check().await.1["saves"]["conflicts"], 0);
    assert_eq!(fs::metadata(&portrait).unwrap().modified().unwrap(), stamp);
    assert!(!folder.join("artist.json").exists());
    app.stop().await;
}

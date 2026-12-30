use super::*;

async fn imports(app: &TestApp) {
    music(app).await;
    let archive = app.data_dir().join("deezer/covers");
    fs::create_dir_all(&archive).unwrap();
    let bytes = fs::read(app.data_dir().join("deezer/artists/99.jpg")).unwrap();
    fs::write(archive.join("99.jpg"), &bytes).unwrap();
    sqlx::query("UPDATE artists SET image_ref=NULL")
        .execute(app.db.write())
        .await
        .unwrap();
    sqlx::query("UPDATE albums SET override_values=json_object('cover_source','deezer','cover_ref','99','cover_hash',?)")
        .bind(melodico_scanner::covers::hash(&bytes)).execute(app.db.write()).await.unwrap();
}

#[tokio::test]
async fn preserve_an_explicit_cover_path_even_before_the_next_scan() {
    let app = TestApp::start().await;
    imports(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    let bytes=json!({"format":"melodico","schemaVersion":2,"type":"album","album":{},"cover":{"path":"custom.jpg"}}).to_string();
    melodico_core::collection::read_album(bytes.as_bytes()).unwrap();
    fs::write(root.join("Set/melodico.json"), &bytes).unwrap();
    let covers = json!({"music":{"covers":"album"}});
    let (_, report) = send_json(&app, &admin, Method::POST, PREVIEW, Some(covers.clone())).await;
    assert_eq!(report[0]["counts"]["conflicts"], 1, "{report}");
    assert_eq!(start(&app, &admin, covers).await, 200);
    let status = wait(&app, &admin).await;
    assert_eq!(status["written"], 1, "{status}");
    assert!(root.join("Solo/cover.jpg").exists());
    assert!(!root.join("Set/cover.jpg").exists());
    assert_eq!(
        fs::read_to_string(root.join("Set/melodico.json")).unwrap(),
        bytes
    );
    app.stop().await;
}

#[tokio::test]
async fn undo_only_removes_the_jpeg_we_created() {
    use melodico_scanner::{covers::portable as images, portable, sync};
    let app = TestApp::start().await;
    imports(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    fs::copy(
        app.data_dir().join("deezer/covers/99.jpg"),
        root.join("Solo/cover.jpg"),
    )
    .unwrap();
    assert_eq!(start(&app, &admin, all()).await, 200);
    let status = wait(&app, &admin).await;
    assert_eq!(status["kept"], 1, "{status}");
    for album in sqlx::query_scalar::<_, i64>("SELECT id FROM albums")
        .fetch_all(app.db.read())
        .await
        .unwrap()
    {
        let mut tx = app.db.begin_write().await.unwrap();
        sqlx::query("UPDATE albums SET override_values='{}' WHERE id=?")
            .bind(album)
            .execute(&mut *tx)
            .await
            .unwrap();
        let mut state = portable::current(&mut tx, album).await.unwrap();
        assert_eq!(state.visible["cover"]["path"], "cover.jpg");
        images::select(&mut tx, album, &mut state, "2026-04-04T00:00:00Z")
            .await
            .unwrap();
        portable::save(&mut tx, album, &state).await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(
            images::flush(&app.db, &root, album, app.data_dir())
                .await
                .unwrap(),
            None
        );
        sync::flush(&app.db, &root, album).await.unwrap();
    }
    assert!(root.join("Solo/cover.jpg").exists());
    assert!(!root.join("Set/cover.jpg").exists());
    let bytes = fs::read(root.join("Set/melodico.json")).unwrap();
    assert!(melodico_core::collection::read_album(&bytes).unwrap()["cover"].is_null());
    app.stop().await;
}

use super::*;

#[tokio::test]
async fn a_read_only_copy_rebuilds_web_and_subsonic_images_without_the_archive() {
    use std::os::unix::fs::PermissionsExt;
    let (_server, app, id, admin, url) = setup().await;
    let dir = app.music_dir().join(DIR);
    fs::remove_file(dir.join("cover.jpg")).unwrap();
    destination(&app, Destination::Album, Destination::Album).await;
    let body = import_body(&app, &admin, id).await;
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    let portable = state(&app, id).await.file;
    let source = album(&app, &admin, id).await;
    let hash = source["cover_hash"].as_str().unwrap();
    let fresh = TestApp::start().await;
    let copy = fresh.music_dir().join("Moved");
    fs::create_dir(&copy).unwrap();
    for file in fs::read_dir(&dir).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), copy.join(file.file_name())).unwrap();
    }
    fs::write(copy.join("artist.jpg"), jpeg([1, 2, 3])).unwrap();
    fs::set_permissions(&copy, fs::Permissions::from_mode(0o555)).unwrap();
    scan(&fresh).await;
    let (_, client) = fresh.user("bruno", "user").await;
    let id: i64 = sqlx::query_scalar("SELECT id FROM albums")
        .fetch_one(fresh.db.read())
        .await
        .unwrap();
    let recovered = album(&fresh, &client, id).await;
    assert_eq!(recovered["cover_hash"], hash);
    assert_eq!(recovered["dominant_color"], source["dominant_color"]);
    assert_eq!(state(&fresh, id).await.visible["cover"], portable["cover"]);
    let (_, key) = fresh.app_key(&client).await;
    let web = client
        .get(fresh.url(&format!("/api/images/album/{id}?size=64&v={hash}")))
        .send()
        .await
        .unwrap();
    let sub = fresh
        .get(&format!(
            "/rest/getCoverArt?v=1.16.1&c=test&apiKey={key}&id=al-{id}&size=64"
        ))
        .await;
    for (response, format, extension) in [
        (web, ImageFormat::WebP, "webp"),
        (sub, ImageFormat::Jpeg, "jpg"),
    ] {
        assert_eq!(response.status(), 200);
        let bytes = response.bytes().await.unwrap();
        let image = image::load_from_memory_with_format(&bytes, format)
            .unwrap()
            .to_rgb8();
        let [red, green, blue] = image.get_pixel(0, 0).0;
        assert!(red > 180 && green < 60 && blue < 60);
        let cache = fresh
            .data_dir()
            .join(format!("cache/images/{hash}-64.{extension}"));
        assert_eq!(fs::read(cache).unwrap(), bytes);
    }
    assert!(!fresh.data_dir().join("deezer/covers/2.jpg").exists());
    fs::set_permissions(&copy, fs::Permissions::from_mode(0o755)).unwrap();
}

#[tokio::test]
async fn a_restored_database_can_read_only_the_matching_copy_without_its_archive() {
    let (_server, app, id, admin, url) = setup().await;
    let path = app.music_dir().join(DIR).join("cover.jpg");
    fs::remove_file(&path).unwrap();
    destination(&app, Destination::Album, Destination::Data).await;
    let body = import_body(&app, &admin, id).await;
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    let selected = fs::read(&path).unwrap();
    let hash = melodico_scanner::covers::hash(&selected);
    fs::remove_dir_all(app.data_dir().join("deezer")).unwrap();
    scan(&app).await;
    let indexed = melodico_scanner::covers::album(&app.db, id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(indexed.source, "deezer");
    let (_, client) = app.user("bruno", "user").await;
    let (_, key) = app.app_key(&client).await;
    let track: i64 = sqlx::query_scalar("SELECT min(id) FROM tracks")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    let web = || client.get(app.url(&format!("/api/images/album/{id}?size=64&v={hash}")));
    fs::write(&path, jpeg([1, 2, 3])).unwrap();
    assert_eq!(web().send().await.unwrap().status(), 404);
    assert!(
        !app.data_dir()
            .join(format!("cache/images/{hash}-64.webp"))
            .exists()
    );
    fs::write(&path, selected).unwrap();
    let response = web().send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "image/webp");
    for (entity, size) in [(format!("al-{id}"), 64), (format!("tr-{track}"), 128)] {
        let response = app
            .get(&format!(
                "/rest/getCoverArt?v=1.16.1&c=test&apiKey={key}&id={entity}&size={size}"
            ))
            .await;
        assert_eq!(response.headers()["content-type"], "image/jpeg");
        assert_eq!(response.headers()["etag"], format!("\"{hash}-{size}\""));
    }
    assert!(!app.data_dir().join("deezer/covers/2.jpg").exists());
}

#[tokio::test]
async fn explicit_recreation_after_keep_database_references_the_new_cover() {
    let (_server, app, id, admin, url) = setup().await;
    let dir = app.music_dir().join(DIR);
    fs::rename(dir.join("cover.jpg"), dir.join("folder.jpg")).unwrap();
    let path = dir.join("melodico.json");
    let original = json!({"format":"melodico","schemaVersion":2,"type":"album","album":{},
        "cover":{"path":"folder.jpg","updatedAt":"2020-03-01T00:00:00Z"}});
    fs::write(&path, original.to_string()).unwrap();
    scan(&app).await;
    destination(&app, Destination::Album, Destination::Album).await;
    fs::remove_file(&path).unwrap();
    scan(&app).await;
    let endpoint = format!("/api/admin/library/albums/{id}/comparison");
    let view = admin
        .get(app.url(&endpoint))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let keep = json!({"action":"keep_database","revision":view["revision"]});
    assert_eq!(post(&app, &admin, &endpoint, &keep).await.0, 204);
    assert!(!path.exists());
    let body = import_body(&app, &admin, id).await;
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    let restored = melodico_core::collection::read_album(&fs::read(path).unwrap()).unwrap();
    assert_eq!(restored["cover"]["path"], "cover.jpg");
    assert_ne!(
        restored["cover"]["updatedAt"],
        original["cover"]["updatedAt"]
    );
    assert_eq!(
        fs::read(dir.join("cover.jpg")).unwrap(),
        jpeg([200, 40, 40])
    );
    assert_eq!(
        fs::read(dir.join("folder.jpg")).unwrap(),
        jpeg([40, 200, 40])
    );
}

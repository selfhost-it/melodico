//! The covers of the playlists over HTTP: the collage follows the tracks, an upload
//! replaces it, "Collage" brings it back.

mod common;

use std::io::Cursor;
use std::time::Duration;

use common::TestApp;
use common::http;
use image::{ImageFormat, Rgb, RgbImage};
use reqwest::Client;
use serde_json::{Value, json};

/// A PNG of `width` × `height` in `color`.
fn png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, Rgb(color));
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).unwrap();
    png.into_inner()
}

/// Five albums `n` (1 to 5), each with a PNG cover in its folder and its track `n`.
async fn albums(app: &TestApp) {
    for n in 1..=5u8 {
        let cover = png(64, 64, [n * 40, 100, 200 - n * 30]);
        let music = app.data_dir().join(format!("music/Album {n}"));
        std::fs::create_dir_all(&music).unwrap();
        std::fs::write(music.join("cover.png"), &cover).unwrap();
        let hash = melodico_scanner::covers::hash(&cover);
        let sql = format!(
            "INSERT INTO folders (id, path, name, mtime) VALUES ({n}, 'Album {n}', 'Album {n}', 0);
             INSERT INTO albums (id, folder_id, title, sort_title, cover_source, cover_ref,
                                 cover_hash)
                 VALUES ({n}, {n}, 'Album {n}', 'Album {n}', 'folder', 'Album {n}/cover.png',
                         '{hash}');
             INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                                 track_no, title, sort_title, codec, container, is_lossless,
                                 is_hires)
                 VALUES ({n}, {n}, {n}, 'Album {n}/01.flac', 1, 0, 'fp{n}', 1, 'Track {n}',
                         'Track {n}', 'flac', 'flac', 1, 0);"
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(app.db.write())
            .await
            .unwrap();
    }
}

/// Sends `method` `path` from `client` with a JSON body: the status.
async fn send(
    app: &TestApp,
    client: &Client,
    method: reqwest::Method,
    path: &str,
    body: Value,
) -> u16 {
    let response = http::send(app, client, method, path, Some(body)).await;
    response.status().as_u16()
}

/// Uploads `bytes` as the cover of the playlist `id`: the status and the error code.
async fn upload(app: &TestApp, client: &Client, id: i64, bytes: Vec<u8>) -> (u16, String) {
    let path = format!("/api/playlists/{id}/covers/upload");
    let response = http::same_origin(app, client, reqwest::Method::POST, &path)
        .header("content-type", "image/png")
        .body(bytes)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap();
    (
        status,
        body["error"]["code"].as_str().unwrap_or("").to_owned(),
    )
}

/// The cover kind and hash of the playlist `id`.
async fn cover(app: &TestApp, client: &Client, id: i64) -> (String, Option<String>) {
    let page: Value = client
        .get(app.url(&format!("/api/playlists/{id}")))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let kind = page["cover_kind"].as_str().unwrap().to_owned();
    (kind, page["cover_hash"].as_str().map(str::to_owned))
}

/// Waits for the collage of the playlist `id` to have a hash other than `old`: the new one.
async fn collage(app: &TestApp, client: &Client, id: i64, old: Option<&str>) -> Option<String> {
    for _ in 0..100 {
        let (kind, hash) = cover(app, client, id).await;
        assert_eq!(kind, "collage");
        if hash.as_deref() != old {
            return hash;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the collage did not change from {old:?}");
}

/// The cover of the playlist `id` from the image service: the status and the size of the image.
async fn image(app: &TestApp, client: &Client, id: i64) -> (u16, Option<(u32, u32)>) {
    let url = app.url(&format!("/api/images/playlist/{id}?size=1024"));
    let response = client.get(url).send().await.unwrap();
    let status = response.status().as_u16();
    let body = response.bytes().await.unwrap();
    let size = image::load_from_memory_with_format(&body, ImageFormat::WebP)
        .ok()
        .map(|image| (image.width(), image.height()));
    (status, size)
}

/// A new playlist of `client`: its id.
async fn create(app: &TestApp, client: &Client) -> i64 {
    let body = json!({ "name": "Mix" });
    let (status, page) = http::send_json(
        app,
        client,
        reqwest::Method::POST,
        "/api/playlists",
        Some(body),
    )
    .await;
    assert_eq!(status, 201);
    page["id"].as_i64().unwrap()
}

#[tokio::test]
async fn the_collage_follows_the_tracks_of_the_playlist() {
    use reqwest::Method as M;
    let app = TestApp::start().await;
    albums(&app).await;
    let (_, anna) = app.user("anna", "user").await;
    let (_, bruno) = app.user("bruno", "user").await;
    let id = create(&app, &anna).await;
    assert_eq!(image(&app, &anna, id).await, (404, None));

    let tracks = json!({ "tracks": [1, 2, 3, 4, 5] });
    let path = format!("/api/playlists/{id}/tracks");
    assert_eq!(send(&app, &anna, M::POST, &path, tracks).await, 204);
    let four = collage(&app, &anna, id, None).await.unwrap();
    assert_eq!(image(&app, &anna, id).await, (200, Some((1024, 1024))));
    let file = app.data_dir().join(format!("playlists/covers/{four}.jpg"));
    assert!(file.is_file());
    assert_eq!(image(&app, &bruno, id).await.0, 404, "not shared");

    // Down to one album: the collage is its cover alone.
    for _ in 0..4 {
        let path = format!("/api/playlists/{id}/tracks/1");
        assert_eq!(send(&app, &anna, M::DELETE, &path, Value::Null).await, 204);
    }
    let one = collage(&app, &anna, id, Some(&four)).await.unwrap();
    assert_ne!(one, four);
    app.stop().await;
}

#[tokio::test]
async fn the_collage_of_a_smart_playlist_follows_its_rules() {
    use reqwest::Method as M;
    let app = TestApp::start().await;
    albums(&app).await;
    let (anna_id, anna) = app.user("anna", "user").await;
    let smart = |rules: Value| json!({ "v": 1, "match": "all", "rules": rules, "order": "title" });
    let body = json!({ "name": "Smart", "smart": smart(json!([])) });
    let (status, page) = http::send_json(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(status, 201);
    let id = page["id"].as_i64().unwrap();
    let four = collage(&app, &anna, id, None).await.unwrap();

    common::library::favor(&app.db, anna_id, "track", 2).await;
    let favorites = smart(json!([{ "field": "favorite", "op": "is", "value": true }]));
    let path = format!("/api/playlists/{id}");
    let edit = json!({ "smart": favorites });
    assert_eq!(send(&app, &anna, M::PATCH, &path, edit).await, 204);
    let one = collage(&app, &anna, id, Some(&four)).await.unwrap();
    assert_ne!(one, four);
    app.stop().await;
}

#[tokio::test]
async fn the_end_of_a_scan_brings_the_collages_up_to_date() {
    let app = TestApp::start().await;
    albums(&app).await;
    let (_, anna) = app.user("anna", "user").await;
    let id = create(&app, &anna).await;
    // Tracks the API did not add, as before an upgrade or after a scan: no collage asked for.
    let sql = format!(
        "INSERT INTO playlist_tracks (playlist_id, position, track_id) VALUES ({id}, 0, 1)"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(app.db.write())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(cover(&app, &anna, id).await, ("collage".into(), None));
    let end = json!({ "id": 1, "kind": "scan", "state": "done", "error": null });
    app.events
        .publish("job.finished", melodico_core::events::Audience::All, &end);
    let made = collage(&app, &anna, id, None).await;
    assert!(made.is_some());

    // A scan that changed no album cover: the collage is not made again. The cover file of album 1
    // is gone, so a new collage would have no cover at all.
    std::fs::remove_file(app.data_dir().join("music/Album 1/cover.png")).unwrap();
    app.events
        .publish("job.finished", melodico_core::events::Audience::All, &end);
    tokio::time::sleep(Duration::from_millis(2000)).await;
    assert_eq!(cover(&app, &anna, id).await, ("collage".into(), made));
    app.stop().await;
}

#[tokio::test]
async fn a_scan_retries_a_collage_after_a_temporary_read_failure() {
    let app = TestApp::start().await;
    albums(&app).await;
    let (_, anna) = app.user("anna", "user").await;
    let id = create(&app, &anna).await;
    let fourth = app.data_dir().join("music/Album 4/cover.png");
    let bytes = std::fs::read(&fourth).unwrap();
    std::fs::remove_file(&fourth).unwrap();
    let path = format!("/api/playlists/{id}/tracks");
    let tracks = json!({ "tracks": [1, 2, 3, 4] });
    assert_eq!(
        send(&app, &anna, reqwest::Method::POST, &path, tracks).await,
        204
    );
    let fallback = collage(&app, &anna, id, None).await.unwrap();

    // The scan sees the same album hashes as before the transient failure.
    std::fs::write(&fourth, bytes).unwrap();
    let end = json!({ "kind": "scan", "state": "done" });
    app.events
        .publish("job.finished", melodico_core::events::Audience::All, &end);
    let grid = collage(&app, &anna, id, Some(&fallback)).await.unwrap();
    let originals = (1..=4)
        .map(|n| std::fs::read(app.data_dir().join(format!("music/Album {n}/cover.png"))).unwrap());
    let expected = melodico_media::images::playlist::collage(originals)
        .unwrap()
        .unwrap();
    assert_eq!(grid, melodico_scanner::covers::hash(&expected));
    app.stop().await;
}

#[tokio::test]
async fn an_uploaded_cover_stays_until_the_owner_goes_back_to_the_collage() {
    use reqwest::Method as M;
    let app = TestApp::start().await;
    albums(&app).await;
    let (_, anna) = app.user("anna", "user").await;
    let (_, bruno) = app.user("bruno", "user").await;
    let id = create(&app, &anna).await;
    let tracks = format!("/api/playlists/{id}/tracks");
    assert_eq!(
        send(&app, &anna, M::POST, &tracks, json!({ "tracks": [2] })).await,
        204
    );
    let made = collage(&app, &anna, id, None).await;

    let text = b"just some text".to_vec();
    assert_eq!(
        upload(&app, &anna, id, text).await,
        (422, "invalid_image".into())
    );
    let photo = png(900, 600, [10, 20, 30]);
    let files = || {
        std::fs::read_dir(app.data_dir().join("playlists/covers"))
            .unwrap()
            .count()
    };
    let before = files();
    assert_eq!(upload(&app, &bruno, id, photo.clone()).await.0, 404);
    assert_eq!(files(), before, "a refused upload leaves no file");
    assert_eq!(upload(&app, &anna, id, photo).await, (201, String::new()));
    let panel: Value = anna
        .get(app.url(&format!("/api/playlists/{id}/covers")))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(panel["collage"][0]["album_id"], 2);
    assert_eq!(panel["cover_kind"], "collage");
    let path = format!("/api/playlists/{id}/cover");
    let choice = json!({"mode":"image","image_id":panel["images"][0]["id"]});
    assert_eq!(send(&app, &anna, M::PUT, &path, choice).await, 204);
    let (kind, hash) = cover(&app, &anna, id).await;
    assert_eq!(kind, "upload");
    assert_eq!(panel["images"][0]["hash"].as_str(), hash.as_deref());
    assert_ne!(hash, made);
    assert_eq!(image(&app, &anna, id).await, (200, Some((1024, 1024))));
    // A change of the tracks keeps the upload.
    assert_eq!(
        send(&app, &anna, M::POST, &tracks, json!({ "tracks": [3] })).await,
        204
    );
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(cover(&app, &anna, id).await, ("upload".into(), hash));

    let choice = json!({"mode":"collage"});
    assert_eq!(send(&app, &bruno, M::PUT, &path, choice.clone()).await, 404);
    assert_eq!(send(&app, &anna, M::PUT, &path, choice).await, 204);
    let active: Option<i64> = sqlx::query_scalar("SELECT cover_id FROM playlists WHERE id=?")
        .bind(id)
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(active, None);
    // Albums 2 and 3: fewer than four, so the cover of album 2 alone, as before the upload.
    assert_eq!(collage(&app, &anna, id, None).await, made);
    app.stop().await;
}

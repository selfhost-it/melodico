//! The search of an album on Deezer, against a fake Deezer (wiremock): the default query,
//! the best match first, an id or a link, the covers of the albums found, and Deezer unreachable.

mod common;

use common::TestApp;
use common::library::load;
use serde_json::{Value, json};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

fn album(server: &MockServer, id: u64, title: &str) -> Value {
    json!({
        "id": id, "title": title, "release_date": "1959-08-17", "label": "Columbia",
        "record_type": "album", "artist": {"id": 3, "name": "Miles Davis"},
        "cover_xl": format!("{}/covers/{id}.jpg", server.uri()), "nb_tracks": 0
    })
}

fn tracks(durations: &[u32]) -> Value {
    let data: Vec<Value> = durations
        .iter()
        .enumerate()
        .map(|(i, d)| {
            json!({"id": i, "title": format!("Track {i}"), "duration": d,
                   "track_position": i + 1, "disk_number": 1, "isrc": null,
                   "artist": {"id": 3, "name": "Miles Davis"}})
        })
        .collect();
    json!({"data": data, "total": durations.len()})
}

/// A JPEG of 8×8 pixels.
fn jpeg() -> Vec<u8> {
    let image = image::RgbImage::from_pixel(8, 8, image::Rgb([200, 40, 40]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .unwrap();
    bytes.into_inner()
}

/// Deezer with two editions of "Kind of Blue": the Legacy Edition (id 1, listed first) and the
/// album of the files (id 2: two tracks of 540 and 360 s, as in the library of the tests).
async fn deezer() -> MockServer {
    let server = MockServer::start().await;
    let found = json!({"data": [
        {"id": 1, "title": "Kind of Blue (Legacy Edition)", "artist": {"id": 3, "name": "Miles Davis"}, "nb_tracks": 4},
        {"id": 2, "title": "Kind of Blue", "artist": {"id": 3, "name": "Miles Davis"}, "nb_tracks": 2}
    ], "total": 2});
    Mock::given(path("/search/album"))
        .respond_with(ResponseTemplate::new(200).set_body_json(found))
        .mount(&server)
        .await;
    let editions: [(u64, &str, &[u32]); 2] = [
        (1, "Kind of Blue (Legacy Edition)", &[540, 360, 600, 420]),
        (2, "Kind of Blue", &[540, 360]),
    ];
    for (id, title, durations) in editions {
        Mock::given(path(format!("/album/{id}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(album(&server, id, title)))
            .mount(&server)
            .await;
        Mock::given(path(format!("/album/{id}/tracks")))
            .respond_with(ResponseTemplate::new(200).set_body_json(tracks(durations)))
            .mount(&server)
            .await;
    }
    Mock::given(path("/covers/2.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg()))
        .expect(..=1)
        .mount(&server)
        .await;
    server
}

async fn search(app: &TestApp, client: &reqwest::Client, album: i64, body: Value) -> (u16, Value) {
    let response = client
        .post(app.url(&format!("/api/albums/{album}/deezer/search")))
        .header("sec-fetch-site", "same-origin")
        .json(&body)
        .send()
        .await
        .unwrap();
    (response.status().as_u16(), response.json().await.unwrap())
}

#[tokio::test]
async fn the_default_query_finds_the_album_of_the_files_first() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (_, admin) = app.user("anna", "admin").await;
    let (status, body) = search(&app, &admin, 1, json!({})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["query"], "Miles Davis Kind of Blue");
    assert_eq!(body["tracks"], 2);
    let results = body["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(
        (results[0]["id"].as_u64(), results[0]["score"].as_u64()),
        (Some(2), Some(100))
    );
    assert_eq!(results[0]["same_durations"], 2);
    assert_eq!(results[0]["label"], "Columbia");
    assert_eq!(results[0]["release_date"], "1959-08-17");
    assert_eq!(results[0]["has_cover"], true);
    assert_eq!(
        (
            results[1]["id"].as_u64(),
            results[1]["track_count"].as_u64()
        ),
        (Some(1), Some(4))
    );
    assert!(results[1]["score"].as_u64() < Some(100));
}

#[tokio::test]
async fn an_id_or_a_link_finds_that_album() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (_, admin) = app.user("anna", "admin").await;
    for q in ["1", "https://www.deezer.com/it/album/1?utm=x"] {
        let (status, body) = search(&app, &admin, 1, json!({"q": q})).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["query"], q);
        assert_eq!(body["results"].as_array().unwrap().len(), 1);
        assert_eq!(body["results"][0]["title"], "Kind of Blue (Legacy Edition)");
    }
}

#[tokio::test]
async fn without_an_artist_the_query_is_the_name_of_the_folder() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    sqlx::query("UPDATE albums SET album_artist_id = NULL, title = 'kob' WHERE id = 1")
        .execute(app.db.write())
        .await
        .unwrap();
    let (_, admin) = app.user("anna", "admin").await;
    let (status, body) = search(&app, &admin, 1, json!({"q": "  "})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["query"], "Kind of Blue");
}

#[tokio::test]
async fn the_covers_of_the_albums_found_come_from_the_archive() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (_, admin) = app.user("anna", "admin").await;
    let cover = |id: u64| {
        admin
            .get(app.url(&format!("/api/deezer/albums/{id}/cover?size=64")))
            .send()
    };
    assert_eq!(
        cover(2).await.unwrap().status(),
        404,
        "no search read it yet"
    );
    search(&app, &admin, 1, json!({})).await;
    for _ in 0..2 {
        let response = cover(2).await.unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "image/webp");
    }
    assert!(app.data_dir().join("deezer/covers/2.jpg").exists());
}

#[tokio::test]
async fn deezer_unreachable_is_a_502_and_bad_input_is_refused() {
    let server = MockServer::start().await;
    Mock::given(path("/search/album"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (_, admin) = app.user("anna", "admin").await;
    let (status, body) = search(&app, &admin, 1, json!({})).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (502, Some("deezer_unreachable"))
    );
    let (status, _) = search(&app, &admin, 1, json!({"q": "x".repeat(201)})).await;
    assert_eq!(status, 422);
    let (status, _) = search(&app, &admin, 99, json!({})).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn a_legacy_editor_cannot_search_after_demotion() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (id, user) = app.user("bruno", "admin").await;
    sqlx::query(
        r#"UPDATE users SET role='user', perm_overrides='{"edit_metadata":true}' WHERE id=?"#,
    )
    .bind(id)
    .execute(app.db.write())
    .await
    .unwrap();
    let (status, body) = search(&app, &user, 1, json!({})).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (403, Some("forbidden"))
    );
    assert!(server.received_requests().await.unwrap().is_empty());
    assert!(!app.data_dir().join("deezer/covers/2.jpg").exists());
    app.stop().await;
}

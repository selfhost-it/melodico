//! Step 2 of the import, against a fake Deezer (wiremock): the table in the two modes, on
//! fields full and empty, the two covers, the archive, and the errors.

mod common;

use std::io::Cursor;

use common::TestApp;
use common::library::{load, write_files};
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// An image of `width` × `height` in `format`.
fn image(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, Rgb([30, 90, 160]));
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

/// Deezer with "Kind of Blue" (id 2): two tracks, a date, a label, two genres and a cover of
/// 40 × 40, each asked for once. Without `extras`, the artist and the cover answer 404.
async fn deezer(extras: bool) -> MockServer {
    let server = MockServer::start().await;
    let album = json!({
        "id": 2, "title": "Kind of Blue", "release_date": "1959-08-17", "label": "Columbia",
        "record_type": "album", "artist": {"id": 3, "name": "Miles Davis"},
        "genres": {"data": [{"id": 129, "name": "Jazz"}, {"id": 2, "name": "Bebop"}]},
        "cover_xl": format!("{}/covers/2.jpg", server.uri()), "nb_tracks": 2
    });
    let data: Vec<Value> = [540, 360]
        .iter()
        .enumerate()
        .map(|(i, d)| {
            json!({"id": i, "title": format!("Track {i}"), "duration": d,
                   "track_position": i + 1, "disk_number": 1, "isrc": null,
                   "artist": {"id": 3, "name": "Miles Davis"}})
        })
        .collect();
    let tracks = json!({"data": data, "total": 2});
    let answers = [
        ("/album/2", ResponseTemplate::new(200).set_body_json(album)),
        (
            "/album/2/tracks",
            ResponseTemplate::new(200).set_body_json(tracks),
        ),
        (
            "/artist/3",
            ResponseTemplate::new(200).set_body_json(json!({"id": 3, "name": "Miles Davis"})),
        ),
        (
            "/covers/2.jpg",
            ResponseTemplate::new(200).set_body_bytes(image(40, 40, ImageFormat::Jpeg)),
        ),
    ];
    for (p, answer) in answers
        .into_iter()
        .filter(|(p, _)| extras || p.starts_with("/album"))
    {
        Mock::given(path(p))
            .respond_with(answer)
            .expect(1)
            .mount(&server)
            .await;
    }
    server
}

/// The library, with a PNG of 60 × 30 as the cover of "Kind of Blue" (album 1).
async fn library(app: &TestApp) {
    load(&app.db).await;
    write_files(&app.music_dir());
    let png = image(60, 30, ImageFormat::Png);
    let reference = "Miles Davis/Kind of Blue/cover.png";
    std::fs::write(app.music_dir().join(reference), &png).unwrap();
    sqlx::query(
        "UPDATE albums SET cover_source = 'folder', cover_ref = ?, cover_hash = ? WHERE id = 1",
    )
    .bind(reference)
    .bind(melodico_scanner::covers::hash(&png))
    .execute(app.db.write())
    .await
    .unwrap();
}

async fn preview(app: &TestApp, client: &reqwest::Client, album: i64, body: Value) -> (u16, Value) {
    let response = client
        .post(app.url(&format!("/api/albums/{album}/deezer/preview")))
        .header("sec-fetch-site", "same-origin")
        .json(&body)
        .send()
        .await
        .unwrap();
    (response.status().as_u16(), response.json().await.unwrap())
}

/// The rows of a preview as (field, file, deezer, result, outcome).
fn rows(body: &Value) -> Vec<[Value; 5]> {
    body["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| ["field", "file", "deezer", "result", "outcome"].map(|key| f[key].clone()))
        .collect()
}

fn row(field: &str, file: Value, deezer: Value, result: Value, outcome: &str) -> [Value; 5] {
    [json!(field), file, deezer, result, json!(outcome)]
}

#[tokio::test]
async fn the_two_modes_on_fields_full_and_empty() {
    let server = deezer(true).await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    library(&app).await;
    let (_, admin) = app.user("anna", "admin").await;
    // The files give no label and no date but the year; their genre is Jazz alone.
    let (status, body) = preview(&app, &admin, 1, json!({"deezer_album_id": 2})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["mode"], "replace");
    let jazz = json!("Jazz");
    let both = json!("Bebop, Jazz");
    assert_eq!(
        rows(&body),
        [
            row(
                "title",
                json!("Kind of Blue"),
                json!("Kind of Blue"),
                json!("Kind of Blue"),
                "same"
            ),
            row(
                "artist",
                json!("Miles Davis"),
                json!("Miles Davis"),
                json!("Miles Davis"),
                "same"
            ),
            row(
                "release_date",
                json!("1959"),
                json!("1959-08-17"),
                json!("1959-08-17"),
                "replaced"
            ),
            row(
                "label",
                Value::Null,
                json!("Columbia"),
                json!("Columbia"),
                "added"
            ),
            row(
                "genres",
                jazz.clone(),
                both.clone(),
                both.clone(),
                "replaced"
            ),
            row("track_count", json!("2"), json!("2"), json!("2"), "same"),
        ]
    );
    let (status, body) = preview(
        &app,
        &admin,
        1,
        json!({"deezer_album_id": 2, "mode": "fill"}),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["mode"], "fill");
    let fill = rows(&body);
    assert_eq!(
        fill[2],
        row(
            "release_date",
            json!("1959"),
            json!("1959-08-17"),
            json!("1959"),
            "kept"
        )
    );
    assert_eq!(
        fill[3],
        row(
            "label",
            Value::Null,
            json!("Columbia"),
            json!("Columbia"),
            "added"
        )
    );
    assert_eq!(fill[4], row("genres", jazz.clone(), both, jazz, "kept"));
}

#[tokio::test]
async fn the_covers_and_their_sizes_come_once_from_deezer() {
    let server = deezer(true).await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    library(&app).await;
    let (_, admin) = app.user("anna", "admin").await;
    for _ in 0..2 {
        let (status, body) = preview(&app, &admin, 1, json!({"deezer_album_id": 2})).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["file_cover"], json!({"width": 60, "height": 30}));
        assert_eq!(body["deezer_cover"], json!({"width": 40, "height": 40}));
    }
    // "Pastel Blues" has no cover; Deezer is not asked again.
    let (_, body) = preview(&app, &admin, 2, json!({"deezer_album_id": 2})).await;
    assert_eq!(body["file_cover"], Value::Null);
    let deezer_dir = app.data_dir().join("deezer");
    for file in ["albums/2.json", "artists/3.json", "covers/2.jpg"] {
        assert!(deezer_dir.join(file).exists(), "{file}");
    }
}

#[tokio::test]
async fn a_dead_cover_or_artist_leaves_the_preview_without_the_deezer_cover() {
    let server = deezer(false).await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    library(&app).await;
    let (_, admin) = app.user("anna", "admin").await;
    let (status, body) = preview(&app, &admin, 1, json!({"deezer_album_id": 2})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(rows(&body).len(), 6);
    assert_eq!(body["file_cover"], json!({"width": 60, "height": 30}));
    assert_eq!(body["deezer_cover"], Value::Null);
}

#[tokio::test]
async fn an_album_that_deezer_does_not_have_is_a_404() {
    let server = MockServer::start().await;
    Mock::given(path("/album/9"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"error": {"type": "DataException", "message": "no data", "code": 800}}),
        ))
        .mount(&server)
        .await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (_, admin) = app.user("anna", "admin").await;
    let (status, body) = preview(&app, &admin, 1, json!({"deezer_album_id": 9})).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (404, Some("not_found"))
    );
    let (status, _) = preview(&app, &admin, 99, json!({"deezer_album_id": 9})).await;
    assert_eq!(status, 404);
    let (status, _) = preview(&app, &admin, 1, json!({"mode": "fill"})).await;
    assert_eq!(status, 422);
    let (status, _) = preview(&app, &admin, 1, json!({"deezer_album_id": 9, "mode": "x"})).await;
    assert_eq!(status, 422);
}

#[tokio::test]
async fn deezer_unreachable_is_a_502_and_a_user_without_the_permission_is_refused() {
    let server = MockServer::start().await;
    Mock::given(path("/album/2"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (_, admin) = app.user("anna", "admin").await;
    let (status, body) = preview(&app, &admin, 1, json!({"deezer_album_id": 2})).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (502, Some("deezer_unreachable"))
    );
    let (_, user) = app.user("bruno", "user").await;
    let (status, body) = preview(&app, &user, 1, json!({"deezer_album_id": 2})).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (403, Some("forbidden_permission"))
    );
}

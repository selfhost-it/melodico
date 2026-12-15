//! `getCoverArt` on `/rest`: each kind of id and size, JPEG from the image service,
//! its cache and `ETag`; `getAvatar` is not supported.

mod common;

use std::io::Cursor;

use common::TestApp;
use common::library::{load, write_files};
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::Value;

/// An image of `width` × `height` in `format`.
fn image(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, Rgb([30, 90, 160]));
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

/// The library, with a PNG of 800 × 400 as the cover of "Kind of Blue" (album 1, tracks 1 and 2)
/// and a JPEG of 300 × 300 in the Deezer archive as the picture of Miles Davis (artist 1, its
/// `image_ref`). Nina Simone (artist 2) has the Deezer id of that picture but no `image_ref`, and
/// John Coltrane (artist 3) an `image_ref` that is not a Deezer id: no picture. The hashes of the
/// cover and of the picture.
async fn library(app: &TestApp) -> (String, String) {
    load(&app.db).await;
    write_files(&app.music_dir());
    let png = image(800, 400, ImageFormat::Png);
    let reference = "Miles Davis/Kind of Blue/cover.png";
    std::fs::write(app.music_dir().join(reference), &png).unwrap();
    let cover = melodico_scanner::covers::hash(&png);
    sqlx::query(
        "UPDATE albums SET cover_source = 'folder', cover_ref = ?, cover_hash = ? WHERE id = 1",
    )
    .bind(reference)
    .bind(&cover)
    .execute(app.db.write())
    .await
    .unwrap();
    let jpeg = image(300, 300, ImageFormat::Jpeg);
    let artists = app.data_dir().join("deezer/artists");
    std::fs::create_dir_all(&artists).unwrap();
    std::fs::write(artists.join("77.jpg"), &jpeg).unwrap();
    sqlx::query(
        "UPDATE artists SET deezer_artist_id = 77, image_ref = CASE id WHEN 1 THEN '77'
         WHEN 3 THEN '../artists/77' END",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    (cover, melodico_scanner::covers::hash(&jpeg))
}

/// A user's id and the parameters of a request of its app.
async fn app_of(app: &TestApp, name: &str) -> (i64, String) {
    let (id, client) = app.user(name, "user").await;
    let (_, key) = app.app_key(&client).await;
    (id, format!("v=1.16.1&c=Substreamer&apiKey={key}"))
}

async fn get(app: &TestApp, query: &str) -> reqwest::Response {
    app.get(&format!("/rest/getCoverArt?{query}")).await
}

/// The code of the error of Subsonic that `method` with `query` answers.
async fn error(app: &TestApp, method: &str, query: &str) -> Value {
    let response = app.get(&format!("/rest/{method}?f=json&{query}")).await;
    assert_eq!(response.status(), 200, "{query}");
    let body: Value = response.json().await.unwrap();
    body["subsonic-response"]["error"]["code"].clone()
}

#[tokio::test]
async fn each_id_gets_its_image_in_the_size_asked() {
    let app = TestApp::start().await;
    let (cover, picture) = library(&app).await;
    let (_, params) = app_of(&app, "giulia").await;
    let cases = [
        ("id=al-1&size=256", &cover, 256, (256, 128)),
        ("id=tr-1&size=100", &cover, 128, (128, 64)),
        ("id=tr-2", &cover, 1024, (800, 400)),
        ("id=al-1&size=5000", &cover, 1024, (800, 400)),
        ("id=ar-1&size=64", &picture, 64, (64, 64)),
        ("id=ar-1&size=0", &picture, 1024, (300, 300)),
    ];
    for (query, hash, size, want) in cases {
        let response = get(&app, &format!("{params}&{query}")).await;
        assert_eq!(response.status(), 200, "{query}");
        let headers = response.headers().clone();
        assert_eq!(headers["content-type"], "image/jpeg", "{query}");
        assert_eq!(headers["etag"], format!("\"{hash}-{size}\""), "{query}");
        assert_eq!(headers["cache-control"], "private, no-cache", "{query}");
        let body = response.bytes().await.unwrap();
        let image = image::load_from_memory_with_format(&body, ImageFormat::Jpeg).unwrap();
        assert_eq!((image.width(), image.height()), want, "{query}");
        let cached = app
            .data_dir()
            .join(format!("cache/images/{hash}-{size}.jpg"));
        assert_eq!(std::fs::read(cached).unwrap(), body, "{query}");
    }
    app.stop().await;
}

#[tokio::test]
async fn an_app_with_the_image_gets_304() {
    let app = TestApp::start().await;
    let (cover, _) = library(&app).await;
    let (_, params) = app_of(&app, "marco").await;
    let url = app.url(&format!("/rest/getCoverArt.view?{params}&id=al-1&size=512"));
    let etag = format!("\"{cover}-512\"");
    let response = app
        .client
        .get(&url)
        .header("if-none-match", &etag)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 304);
    assert_eq!(response.headers()["etag"], etag.as_str());
    let other = app
        .client
        .get(&url)
        .header("if-none-match", "\"other-512\"")
        .send()
        .await
        .unwrap();
    assert_eq!(other.status(), 200);
    app.stop().await;
}

#[tokio::test]
async fn ids_without_an_image_are_not_found() {
    let app = TestApp::start().await;
    library(&app).await;
    let (id, params) = app_of(&app, "sara").await;
    let cases = [
        ("id=al-2", 70),
        ("id=al-99", 70),
        ("id=tr-3", 70),
        ("id=tr-99", 70),
        ("id=1", 70),
        ("id=ar-2", 70),
        ("id=ar-3", 70),
        ("id=ar-99", 70),
        ("id=pl-1", 70),
        ("id=xyz", 70),
        ("", 10),
        ("id=al-1&size=large", 0),
    ];
    for (query, code) in cases {
        let query = format!("{params}&{query}");
        assert_eq!(error(&app, "getCoverArt", &query).await, code, "{query}");
    }
    assert_eq!(
        error(&app, "getAvatar", &format!("{params}&username=sara")).await,
        0
    );
    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let query = format!("{params}&id=al-1");
    assert_eq!(error(&app, "getCoverArt", &query).await, 50);
    app.stop().await;
}

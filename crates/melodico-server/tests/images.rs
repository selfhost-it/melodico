//! The images of the library: sizes, cache, `ETag` and 304.

mod common;

use std::io::Cursor;

use common::TestApp;
use image::{ImageFormat, Rgb, RgbImage};

/// A PNG of `width` × `height` and `color`.
fn png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, Rgb(color));
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).unwrap();
    png.into_inner()
}

/// An album whose cover is the PNG `name` in the music folder, of `width` × `height`; its id.
async fn album(app: &TestApp, name: &str, width: u32, height: u32) -> i64 {
    let png = png(width, height, [30, 90, 160]);
    let music = app.data_dir().join("music");
    std::fs::create_dir_all(&music).unwrap();
    std::fs::write(music.join(name), &png).unwrap();
    let hash = melodico_scanner::covers::hash(&png);
    let folder: i64 = sqlx::query_scalar(
        "INSERT INTO folders (path, name, mtime) VALUES (?1, ?1, 0) RETURNING id",
    )
    .bind(name)
    .fetch_one(app.db.write())
    .await
    .unwrap();
    sqlx::query_scalar(
        "INSERT INTO albums (folder_id, title, sort_title, cover_source, cover_ref, cover_hash)
         VALUES (?1, ?2, ?2, 'folder', ?2, ?3) RETURNING id",
    )
    .bind(folder)
    .bind(name)
    .bind(hash)
    .fetch_one(app.db.write())
    .await
    .unwrap()
}

async fn hash_of(app: &TestApp, id: i64) -> String {
    sqlx::query_scalar("SELECT cover_hash FROM albums WHERE id = ?")
        .bind(id)
        .fetch_one(app.db.read())
        .await
        .unwrap()
}

#[tokio::test]
async fn a_cover_comes_as_a_webp_of_its_size_and_is_cached() {
    let app = TestApp::start().await;
    let id = album(&app, "cover.png", 800, 400).await;
    let hash = hash_of(&app, id).await;
    let (_, user) = app.user("ascolto", "user").await;
    for (size, want) in [(256, (256, 128)), (1024, (800, 400))] {
        let response = user
            .get(app.url(&format!("/api/images/album/{id}?size={size}&v={hash}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let headers = response.headers().clone();
        assert_eq!(headers["content-type"], "image/webp");
        assert_eq!(headers["etag"], format!("\"{hash}-{size}\""));
        assert_eq!(
            headers["cache-control"],
            "private, max-age=31536000, immutable"
        );
        let body = response.bytes().await.unwrap();
        let image = image::load_from_memory_with_format(&body, ImageFormat::WebP).unwrap();
        assert_eq!((image.width(), image.height()), want);
        let cached = app
            .data_dir()
            .join(format!("cache/images/{hash}-{size}.webp"));
        assert_eq!(std::fs::read(cached).unwrap(), body);
    }
    app.stop().await;
}

#[tokio::test]
async fn a_client_with_the_image_gets_304() {
    let app = TestApp::start().await;
    let id = album(&app, "front.png", 100, 100).await;
    let hash = hash_of(&app, id).await;
    let (_, user) = app.user("ascolto", "user").await;
    let url = app.url(&format!("/api/images/album/{id}?size=64"));
    let etag = format!("\"{hash}-64\"");
    let again = user
        .get(&url)
        .header("if-none-match", &etag)
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 304);
    assert_eq!(app.state.images.cache_size(), 0);
    assert_eq!(again.headers()["etag"], etag.as_str());
    // Without the hash in the URL the browser asks again each time.
    assert_eq!(again.headers()["cache-control"], "no-cache");
    let other = user
        .get(&url)
        .header("if-none-match", "\"other-64\"")
        .send()
        .await
        .unwrap();
    assert_eq!(other.status(), 200);
    app.stop().await;
}

#[tokio::test]
async fn a_stale_v_gets_no_cache() {
    let app = TestApp::start().await;
    let id = album(&app, "stale.png", 100, 100).await;
    let (_, user) = app.user("ascolto", "user").await;
    // A `v` other than the current hash: the browser must ask again, not keep it for a year.
    let response = user
        .get(app.url(&format!("/api/images/album/{id}?size=64&v=stale")))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["cache-control"], "no-cache");
    app.stop().await;
}

#[tokio::test]
async fn without_a_cover_or_with_a_bad_size_there_is_no_image() {
    let app = TestApp::start().await;
    let id = album(&app, "cover.png", 10, 10).await;
    let (_, user) = app.user("ascolto", "user").await;
    let status = async |path: String| user.get(app.url(&path)).send().await.unwrap().status();
    assert_eq!(
        status(format!("/api/images/album/{id}?size=100")).await,
        400
    );
    assert_eq!(status(format!("/api/images/album/{id}")).await, 400);
    assert_eq!(
        status("/api/images/album/999?size=64".to_owned()).await,
        404
    );
    std::fs::remove_file(app.data_dir().join("music/cover.png")).unwrap();
    assert_eq!(status(format!("/api/images/album/{id}?size=64")).await, 404);
    let anonymous = app
        .client
        .get(app.url(&format!("/api/images/album/{id}?size=64")))
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 401);
    app.stop().await;
}

#[tokio::test]
async fn a_cover_changed_since_the_scan_is_not_served_under_the_old_hash() {
    let app = TestApp::start().await;
    let id = album(&app, "cover.png", 100, 100).await;
    let hash = hash_of(&app, id).await;
    let (_, user) = app.user("ascolto", "user").await;
    std::fs::write(
        app.data_dir().join("music/cover.png"),
        png(100, 100, [200, 40, 40]),
    )
    .unwrap();
    let url = app.url(&format!("/api/images/album/{id}?size=64&v={hash}"));
    let response = user.get(&url).send().await.unwrap();
    assert_eq!(response.status(), 404);
    let cached = app.data_dir().join(format!("cache/images/{hash}-64.webp"));
    assert!(!cached.exists());
    app.stop().await;
}

#[tokio::test]
async fn an_artist_with_a_picture_gets_it_and_one_without_gets_404() {
    let app = TestApp::start().await;
    let (_, user) = app.user("ascolto", "user").await;
    let jpeg = {
        let image = RgbImage::from_pixel(300, 200, Rgb([30, 90, 160]));
        let mut jpeg = Cursor::new(Vec::new());
        image.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
        jpeg.into_inner()
    };
    let pictures = app.data_dir().join("deezer/artists");
    std::fs::create_dir_all(&pictures).unwrap();
    std::fs::write(pictures.join("77.jpg"), &jpeg).unwrap();
    // Miles Davis has the picture; Nina Simone none; John Coltrane a reference that is not a
    // Deezer id, which would leave the folder.
    sqlx::query(
        "INSERT INTO artists (id, name, sort_name, name_norm, image_ref) VALUES
         (1, 'Miles Davis', 'Miles Davis', 'miles davis', '77'),
         (2, 'Nina Simone', 'Nina Simone', 'nina simone', NULL),
         (3, 'John Coltrane', 'John Coltrane', 'john coltrane', '../artists/77')",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    // `v` is the image of the artist, its Deezer id: the picture is immutable without being read
    // to compute its hash first.
    let hash = melodico_scanner::covers::hash(&jpeg);
    let response = user
        .get(app.url("/api/images/artist/1?size=128&v=77"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "image/webp");
    assert_eq!(response.headers()["etag"], format!("\"{hash}-128\""));
    assert_eq!(
        response.headers()["cache-control"],
        "private, max-age=31536000, immutable"
    );
    let body = response.bytes().await.unwrap();
    let image = image::load_from_memory_with_format(&body, ImageFormat::WebP).unwrap();
    assert_eq!((image.width(), image.height()), (128, 85));
    let status = async |path: &str| user.get(app.url(path)).send().await.unwrap().status();
    for id in [2, 3, 999] {
        assert_eq!(
            status(&format!("/api/images/artist/{id}?size=64")).await,
            404
        );
    }
    assert_eq!(status("/api/images/artist/1").await, 400);
    app.stop().await;
}

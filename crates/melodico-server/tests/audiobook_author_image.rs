#[path = "audiobooks/author_fixture.rs"]
mod author_fixture;
mod common;

use author_fixture::{author_event, authors_app};
use common::TestApp;
use image::{ImageFormat, Rgb, RgbImage};
use reqwest::{Client, Response};
use serde_json::Value;
use std::io::Cursor;

fn png(red: u8) -> Vec<u8> {
    let image = RgbImage::from_pixel(120, 80, Rgb([red, 80, 20]));
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).unwrap();
    png.into_inner()
}

fn url(app: &TestApp, id: i64) -> String {
    app.url(&format!("/api/audiobooks/authors/{id}/image"))
}

async fn upload(app: &TestApp, client: &Client, id: i64, data: Vec<u8>) -> Response {
    client
        .put(url(app, id))
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "image/png")
        .body(data)
        .send()
        .await
        .unwrap()
}

async fn remove(app: &TestApp, client: &Client, id: i64) -> Response {
    client
        .delete(url(app, id))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap()
}

async fn hash(app: &TestApp, client: &Client) -> String {
    let list = client
        .get(app.url("/api/audiobooks/authors"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    list["items"][0]["image"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn portraits_are_shared_until_the_last_author_replaces_or_removes_them() {
    let (app, admin) = authors_app().await;
    let (_, reader) = app.user("reader", "user").await;
    let mut events = common::sse::open(&app, &reader).await;
    let path = |hash: &str| {
        app.data_dir()
            .join("audiobooks/authors")
            .join(format!("{hash}.jpg"))
    };
    assert_eq!(upload(&app, &admin, 1, png(255)).await.status(), 204);
    author_event(&mut events, 1).await;
    let first = hash(&app, &reader).await;
    assert_eq!(image::image_dimensions(path(&first)).unwrap(), (1024, 1024));
    let image = url(&app, 1);
    for size in [64, 128, 256, 512, 1024] {
        let version = format!("{image}?size={size}&v={first}");
        let response = reader.get(&version).send().await.unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "image/webp");
        assert_eq!(
            response.headers()["cache-control"],
            "private, max-age=31536000, immutable"
        );
        let tag = response.headers()["etag"].clone();
        let data = response.bytes().await.unwrap();
        assert_eq!(image::load_from_memory(&data).unwrap().width(), size);
        let fresh = reader
            .get(version)
            .header("if-none-match", tag)
            .send()
            .await
            .unwrap();
        assert_eq!(fresh.status(), 304);
    }
    assert_eq!(upload(&app, &admin, 1, png(0)).await.status(), 204);
    author_event(&mut events, 1).await;
    let second = hash(&app, &admin).await;
    assert!(!path(&first).exists());
    let response = reader
        .get(format!("{image}?size=64&v={first}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.headers()["cache-control"], "no-cache");
    assert_eq!(upload(&app, &admin, 2, png(0)).await.status(), 204);
    author_event(&mut events, 2).await;
    assert_eq!(remove(&app, &admin, 1).await.status(), 204);
    author_event(&mut events, 1).await;
    assert!(path(&second).exists());
    assert_eq!(remove(&app, &admin, 2).await.status(), 204);
    author_event(&mut events, 2).await;
    assert!(!path(&second).exists());
    assert_eq!(remove(&app, &admin, 2).await.status(), 204);
    let response = reader.get(format!("{image}?size=64")).send().await.unwrap();
    assert_eq!(response.status(), 404);
    drop(events);
    app.stop().await;
}

#[tokio::test]
async fn author_images_require_a_credit_permission_and_valid_image() {
    let (app, admin) = authors_app().await;
    let (_, reader) = app.user("reader", "user").await;
    assert_eq!(upload(&app, &reader, 1, png(80)).await.status(), 403);
    assert_eq!(remove(&app, &reader, 1).await.status(), 403);
    assert_eq!(upload(&app, &admin, 99, vec![]).await.status(), 404);
    assert_eq!(remove(&app, &admin, 99).await.status(), 404);
    let invalid = upload(&app, &admin, 1, b"text".to_vec()).await;
    assert_eq!(invalid.status(), 422);
    assert_eq!(
        invalid.json::<Value>().await.unwrap()["error"]["code"],
        "invalid_image"
    );
    let large = upload(&app, &admin, 1, vec![0; 10 * 1024 * 1024 + 1]).await;
    assert_eq!(large.status(), 413);
    assert_eq!(
        large.json::<Value>().await.unwrap()["error"]["code"],
        "payload_too_large"
    );
    let image = url(&app, 1);
    assert_eq!(
        reader
            .get(format!("{image}?size=42"))
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    sqlx::query("UPDATE audiobook_authors SET image_hash='../outside', image_ref='../outside.jpg'")
        .execute(app.db.write())
        .await
        .unwrap();
    let outside = app.data_dir().join("audiobooks/outside.jpg");
    std::fs::create_dir_all(app.data_dir().join("audiobooks/authors")).unwrap();
    std::fs::write(&outside, png(100)).unwrap();
    assert_eq!(
        reader
            .get(format!("{image}?size=64"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(remove(&app, &admin, 1).await.status(), 204);
    assert!(outside.exists());
    app.stop().await;
}

//! Cover history, selection and thumbnail access over HTTP.
mod common;

use common::TestApp;
use melodico_core::{
    ai::{Function, usage},
    playlists,
};
use reqwest::{Client, RequestBuilder, Response};
use serde_json::{Value, json};
use std::io::Cursor;

fn png(width: u32) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(
        width,
        800,
        image::Rgb([if width == 600 { 10 } else { 200 }, 0, 0]),
    )
    .write_to(&mut buffer, image::ImageFormat::Png)
    .unwrap();
    buffer.into_inner()
}

async fn send(request: RequestBuilder, status: u16) -> Response {
    let response = request
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), status, "{}", response.url().path());
    response
}

async fn panel(client: &Client, path: &str) -> Value {
    send(client.get(format!("{path}/covers")), 200)
        .await
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn saving_and_selecting_are_separate_and_only_inactive_images_can_be_deleted() {
    let app = TestApp::start().await;
    let (user, owner) = app.user("anna", "user").await;
    let id = playlists::create(&app.db, user, "Mix", "").await.unwrap();
    let other = playlists::create(&app.db, user, "Other", "").await.unwrap();
    let path = app.url(&format!("/api/playlists/{id}"));
    let upload = || {
        owner
            .post(format!(
                "{path}/covers/upload?name=C%3A%5Cdir%2F%20night.png%20"
            ))
            .header("content-type", "image/png")
    };
    send(upload().body(png(599)), 422).await;
    send(upload().body(vec![0u8; (10 << 20) + 1]), 413).await;
    assert_eq!(panel(&owner, &path).await["images"], json!([]));
    let first: Value = send(upload().body(png(600)), 201)
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(first["name"], "night.png");
    assert_eq!(first["source"], "upload");
    let second: Value = send(upload().body(png(601)), 201)
        .await
        .json()
        .await
        .unwrap();
    usage::take(
        &app.db,
        user,
        Function::CoverImage,
        &usage::today(),
        usage::Limits::default(),
    )
    .await
    .unwrap()
    .unwrap();
    app.ai_calls_past_midnight().await;
    let data = panel(&owner, &path).await;
    assert_eq!(data["usage"], json!({"used":1,"limit":10}));
    assert_eq!(data["collage"], json!([]));
    assert_eq!(data["cover_kind"], "collage");
    assert!(data["cover_id"].is_null());
    assert_eq!(data["images"], json!([second, first]));
    assert_ne!(first["hash"], second["hash"]);
    let choice = json!({"mode":"image","image_id":first["id"]});
    let put = || owner.put(format!("{path}/cover"));
    send(put().json(&json!({"mode":"image"})), 422).await;
    send(put().json(&json!({"mode":"collage","foo":1})), 422).await;
    send(
        owner
            .put(app.url(&format!("/api/playlists/{other}/cover")))
            .json(&choice),
        404,
    )
    .await;
    send(put().json(&choice), 204).await;
    let data = panel(&owner, &path).await;
    assert_eq!(data["cover_id"], first["id"]);
    assert_eq!(data["cover_kind"], "upload");
    let hash = first["hash"].as_str().unwrap();
    let active = app.url(&format!("/api/images/playlist/{id}"));
    let etag = format!("\"{hash}-256\"");
    let response = send(owner.get(format!("{active}?size=256")), 200).await;
    assert_eq!(response.headers()["etag"], etag);
    let (_, key) = app.app_key(&owner).await;
    let art = app
        .get(&format!(
            "/rest/getCoverArt?v=1.16.1&c=test&apiKey={key}&id=pl-{id}&size=256"
        ))
        .await;
    assert_eq!(art.headers()["etag"], etag);
    let del = |item: &Value| owner.delete(format!("{path}/covers/{}", item["id"]));
    let error: Value = send(del(&first), 409).await.json().await.unwrap();
    assert_eq!(error["error"]["code"], "in_use");
    send(del(&second), 204).await;
    send(del(&second), 404).await;
    send(put().json(&json!({"mode":"collage"})), 204).await;
    assert!(panel(&owner, &path).await["cover_id"].is_null());
    send(del(&first), 204).await;
    app.stop().await;
}

#[tokio::test]
async fn history_is_private_except_for_admins_on_shared_playlists() {
    let app = TestApp::start().await;
    let (user, owner) = app.user("anna", "user").await;
    let (_, reader) = app.user("bruno", "user").await;
    let (_, admin) = app.user("claudia", "admin").await;
    let id = playlists::create(&app.db, user, "Mix", "").await.unwrap();
    let path = app.url(&format!("/api/playlists/{id}"));
    let image: Value = send(
        owner.post(format!("{path}/covers/upload")).body(png(600)),
        201,
    )
    .await
    .json()
    .await
    .unwrap();
    let thumb = app.url(&format!(
        "/api/images/playlist/{id}/covers/{}?size=256&v={}",
        image["id"],
        image["hash"].as_str().unwrap()
    ));
    send(admin.get(&thumb), 404).await;
    send(reader.get(&thumb), 404).await;
    send(owner.patch(&path).json(&json!({"shared":true})), 204).await;
    send(reader.get(&thumb), 403).await;
    let response = send(admin.get(&thumb), 200).await;
    assert_eq!(response.headers()["content-type"], "image/webp");
    assert!(
        response.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
    send(admin.delete(format!("{path}/covers/{}", image["id"])), 204).await;
    send(owner.get(&thumb), 404).await;
    app.stop().await;
}

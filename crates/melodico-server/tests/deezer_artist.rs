//! "Cerca immagine", against a fake Deezer (wiremock): the artists found with a picture,
//! the picture of one, and the choice of it as the image of an artist of the library.

mod common;

use std::io::Cursor;

use common::TestApp;
use common::library::load;
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Deezer with two "Miles Davis": the first with a picture, asked for `pictures` times, the second
/// without.
async fn deezer(pictures: u64) -> MockServer {
    let server = MockServer::start().await;
    let found = json!({"total": 2, "data": [
        {"id": 3, "name": "Miles Davis", "nb_album": 120,
         "picture_xl": format!("{}/pictures/3.jpg", server.uri())},
        {"id": 4, "name": "Miles Davis Tribute", "nb_album": 1, "picture_xl": ""},
    ]});
    Mock::given(path("/search/artist"))
        .respond_with(ResponseTemplate::new(200).set_body_json(found))
        .mount(&server)
        .await;
    let mut jpeg = Cursor::new(Vec::new());
    RgbImage::from_pixel(40, 40, Rgb([40, 40, 200]))
        .write_to(&mut jpeg, ImageFormat::Jpeg)
        .unwrap();
    Mock::given(path("/pictures/3.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg.into_inner()))
        .expect(pictures)
        .mount(&server)
        .await;
    server
}

async fn send(request: reqwest::RequestBuilder, body: &Value) -> (u16, Value) {
    let response = request
        .header("sec-fetch-site", "same-origin")
        .json(body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn an_artist_takes_the_picture_chosen_on_deezer() {
    let server = deezer(1).await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (_, admin) = app.user("anna", "admin").await;
    let search = admin.post(app.url("/api/artists/1/deezer/search"));
    let (status, body) = send(search, &json!({})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!({"query": "Miles Davis", "results": [{"id": 3, "name": "Miles Davis", "albums": 120}]})
    );
    let picture = admin.get(app.url("/api/deezer/artists/3/picture?size=128"));
    let picture = picture.send().await.unwrap();
    assert_eq!(picture.status(), 200);
    assert_eq!(picture.headers()["content-type"], "image/webp");

    let (status, body) = send(
        admin.put(app.url("/api/artists/1/image")),
        &json!({"deezer_artist_id": 3}),
    )
    .await;
    assert_eq!(status, 204, "{body}");
    let artist: Value = admin
        .get(app.url("/api/artists/1"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(artist["artist"]["image"], "3", "{artist}");
    let image = admin
        .get(app.url("/api/images/artist/1?size=64"))
        .send()
        .await
        .unwrap();
    assert_eq!(image.status(), 200);
}

#[tokio::test]
async fn an_artist_without_a_picture_or_a_user_without_the_permission_is_refused() {
    let server = deezer(0).await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (_, admin) = app.user("anna", "admin").await;
    let search = admin.post(app.url("/api/artists/1/deezer/search"));
    assert_eq!(send(search, &json!({"q": "Miles"})).await.0, 200);
    let (status, body) = send(
        admin.put(app.url("/api/artists/1/image")),
        &json!({"deezer_artist_id": 4}),
    )
    .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (422, Some("no_picture"))
    );
    let unknown = admin.post(app.url("/api/artists/99/deezer/search"));
    assert_eq!(send(unknown, &json!({})).await.0, 404);
    // An artist no search found is not asked of Deezer.
    let picture = admin.get(app.url("/api/deezer/artists/5/picture?size=128"));
    assert_eq!(picture.send().await.unwrap().status(), 404);
    let (_, user) = app.user("bruno", "user").await;
    for request in [
        user.post(app.url("/api/artists/1/deezer/search")),
        user.put(app.url("/api/artists/1/image")),
    ] {
        let (status, body) = send(request, &json!({"deezer_artist_id": 3})).await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (403, Some("forbidden_permission"))
        );
    }
}

//! Personal stations, favorites and history of the radio, against a fake station.

mod common;

use std::net::SocketAddr;

use axum::Router;
use axum::http::header::CONTENT_TYPE;
use axum::routing::get;
use common::TestApp;
use melodico_media::outbound::Outbound;
use melodico_media::radio::Streams;
use melodico_providers::radio_browser::Clicks;
use melodico_server::Site;
use melodico_server::setup::Setup;
use reqwest::{Client, Method};
use serde_json::{Value, json};
use tokio::net::TcpListener;

/// A fake station: `/live` is audio, `/hls.m3u8` an HLS stream, `/page` a web page.
async fn station() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new()
        .route(
            "/live",
            get(|| async { ([(CONTENT_TYPE, "audio/mpeg")], vec![b'a'; 4096]) }),
        )
        .route(
            "/hls.m3u8",
            get(|| async {
                let hls = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=128000\nlow.m3u8\n";
                ([(CONTENT_TYPE, "application/vnd.apple.mpegurl")], hls)
            }),
        )
        .route(
            "/page",
            get(|| async { ([(CONTENT_TYPE, "text/html")], "<html>") }),
        );
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    address
}

/// The app, where the public name `radio.test` leads to the fake station; the station also
/// answers on 127.0.0.1, a local address. The catalog has the station `cat`.
async fn start() -> (TestApp, u16) {
    let address = station().await;
    let streams = Streams::with(
        Outbound::resolving("radio.test", address),
        Outbound::new(true).unwrap(),
    );
    let nowhere = url::Url::parse("http://127.0.0.1:9/").unwrap();
    let clicks = Clicks::new(Some(vec![nowhere]));
    let app = TestApp::start_radio(Site::default(), Setup::default(), streams, clicks).await;
    sqlx::query(
        "INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, \
         countrycode, country, state, language, tags, codec, bitrate, votes, clickcount, \
         lastcheckok) VALUES ('cat', 'Catalogo', ?, '', '', '', 'IT', 'Italy', '', '', '', \
         'MP3', 128, 0, 0, 1)",
    )
    .bind(format!("http://radio.test:{}/live", address.port()))
    .execute(app.db.write())
    .await
    .unwrap();
    (app, address.port())
}

/// Sends `method` to `path` with `body` as a page of the app: status and JSON body (null if none).
async fn send(
    app: &TestApp,
    client: &Client,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let mut request = client
        .request(method, app.url(path))
        .header("sec-fetch-site", "same-origin");
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    let text = response.text().await.unwrap();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

async fn status_of_stream(app: &TestApp, client: &Client, id: &str) -> u16 {
    let url = app.url(&format!("/api/radio/stations/{id}/stream"));
    client.get(url).send().await.unwrap().status().as_u16()
}

#[tokio::test]
async fn a_personal_station_is_private_until_an_admin_publishes_it() {
    let (app, port) = start().await;
    let (_, anna) = app.user("anna", "user").await;
    let (_, bruno) = app.user("bruno", "user").await;
    let (_, admin) = app.user("admin", "admin").await;
    let live = format!("http://radio.test:{port}/live");
    let given = json!({ "name": "Mia", "url": live, "homepage": "https://mia.example/" });
    let (status, created) = send(
        &app,
        &anna,
        Method::POST,
        "/api/radio/custom-stations",
        Some(given),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    assert_eq!(
        (created["mine"].clone(), created["published"].clone()),
        (json!(true), json!(false))
    );
    assert_eq!(created["url"], live);
    let id = created["id"].as_str().unwrap().to_owned();
    let list = |client: Client| {
        let app = &app;
        async move {
            send(
                app,
                &client,
                Method::GET,
                "/api/radio/custom-stations",
                None,
            )
            .await
            .1
        }
    };
    assert_eq!(list(anna.clone()).await.as_array().unwrap().len(), 1);
    assert_eq!(list(bruno.clone()).await, json!([]));
    assert_eq!(
        list(admin.clone()).await,
        json!([]),
        "not in the admin's radio"
    );
    assert_eq!(status_of_stream(&app, &bruno, &id).await, 404);
    let favorite = format!("/api/radio/favorites/{id}");
    assert_eq!(
        send(&app, &bruno, Method::PUT, &favorite, None).await.0,
        404
    );
    assert_eq!(status_of_stream(&app, &anna, &id).await, 200);
    // The admin sees it among the stations to publish, and publishes it.
    let (_, every) = send(
        &app,
        &admin,
        Method::GET,
        "/api/admin/radio/custom-stations",
        None,
    )
    .await;
    assert_eq!(every[0]["id"], id.as_str());
    let publish = format!("/api/admin/radio/custom-stations/{id}");
    let on = Some(json!({ "published": true }));
    assert_eq!(
        send(&app, &anna, Method::PUT, &publish, on.clone()).await.0,
        403
    );
    assert_eq!(send(&app, &admin, Method::PUT, &publish, on).await.0, 204);
    let seen = list(bruno.clone()).await;
    assert_eq!(seen[0]["name"], "Mia");
    assert_eq!(seen[0]["mine"], false);
    assert!(
        seen[0].get("url").is_none(),
        "the URL is the owner's: {seen}"
    );
    assert_eq!(status_of_stream(&app, &bruno, &id).await, 200);
    // Only the owner changes or deletes it.
    let path = format!("/api/radio/custom-stations/{id}");
    let renamed = json!({ "name": "Nostra", "url": live });
    assert_eq!(
        send(&app, &bruno, Method::PUT, &path, Some(renamed.clone()))
            .await
            .0,
        404
    );
    assert_eq!(send(&app, &admin, Method::DELETE, &path, None).await.0, 404);
    let (status, changed) = send(&app, &anna, Method::PUT, &path, Some(renamed)).await;
    assert_eq!((status, changed["name"].clone()), (200, json!("Nostra")));
    assert_eq!(
        changed["published"], false,
        "a change waits for the admin again"
    );
    assert_eq!(status_of_stream(&app, &bruno, &id).await, 404);
    assert_eq!(send(&app, &anna, Method::DELETE, &path, None).await.0, 204);
    assert_eq!(list(bruno).await, json!([]));
    app.stop().await;
}

#[tokio::test]
async fn hls_streams_are_refused_with_a_clear_message() {
    let (app, port) = start().await;
    let (_, anna) = app.user("anna", "user").await;
    let hls_url = format!("http://radio.test:{port}/hls.m3u8");
    let hls_file = "#EXTM3U\n#EXT-X-TARGETDURATION:10\nhttp://radio.test/1.ts\n";
    for body in [
        json!({ "name": "Hls", "url": hls_url }),
        json!({ "name": "Hls", "playlist": hls_file }),
    ] {
        let (status, error) = send(
            &app,
            &anna,
            Method::POST,
            "/api/radio/custom-stations",
            Some(body),
        )
        .await;
        assert_eq!(status, 422);
        assert_eq!(error["error"]["code"], "hls_not_supported");
        assert!(error["error"]["message"].as_str().unwrap().contains("HLS"));
    }
    let test = Some(json!({ "url": hls_url }));
    let (status, error) = send(
        &app,
        &anna,
        Method::POST,
        "/api/radio/custom-stations/test",
        test,
    )
    .await;
    assert_eq!(
        (status, error["error"]["code"].clone()),
        (422, json!("hls_not_supported"))
    );
    let page = Some(json!({ "name": "Page", "url": format!("http://radio.test:{port}/page") }));
    let (status, error) = send(
        &app,
        &anna,
        Method::POST,
        "/api/radio/custom-stations",
        page,
    )
    .await;
    assert_eq!(
        (status, error["error"]["code"].clone()),
        (422, json!("station_unavailable"))
    );
    let (_, none) = send(&app, &anna, Method::GET, "/api/radio/custom-stations", None).await;
    assert_eq!(none, json!([]));
    app.stop().await;
}

#[tokio::test]
async fn only_an_admin_adds_a_station_of_the_local_network() {
    let (app, port) = start().await;
    let (_, anna) = app.user("anna", "user").await;
    let (_, admin) = app.user("admin", "admin").await;
    let lan = format!("http://127.0.0.1:{port}/live");
    let test = Some(json!({ "url": lan }));
    let path = "/api/radio/custom-stations/test";
    let (status, error) = send(&app, &anna, Method::POST, path, test.clone()).await;
    assert_eq!(
        (status, error["error"]["code"].clone()),
        (422, json!("station_unavailable"))
    );
    let message = error["error"]["message"].as_str().unwrap();
    assert_eq!(
        message, "the station cannot be played",
        "the reason, which can tell the local network, is for an admin only"
    );
    let given = Some(json!({ "name": "Lan", "url": lan }));
    let path = "/api/radio/custom-stations";
    assert_eq!(
        send(&app, &anna, Method::POST, path, given.clone()).await.0,
        422
    );
    let (status, tried) = send(
        &app,
        &admin,
        Method::POST,
        "/api/radio/custom-stations/test",
        test,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(tried["content_type"], "audio/mpeg");
    let (status, created) = send(&app, &admin, Method::POST, path, given).await;
    assert_eq!(status, 201);
    // Published, it plays for a user too: the exception belongs to the station.
    let id = created["id"].as_str().unwrap();
    let publish = format!("/api/admin/radio/custom-stations/{id}");
    let on = Some(json!({ "published": true }));
    assert_eq!(send(&app, &admin, Method::PUT, &publish, on).await.0, 204);
    assert_eq!(status_of_stream(&app, &anna, id).await, 200);
    app.stop().await;
}

#[tokio::test]
async fn a_station_comes_from_the_first_entry_of_an_uploaded_playlist() {
    let (app, port) = start().await;
    let (_, anna) = app.user("anna", "user").await;
    let pls = format!(
        "[playlist]\nNumberOfEntries=2\nFile1=http://radio.test:{port}/live\nTitle1=Mia\n\
         File2=http://radio.test:{port}/page\n"
    );
    let given = Some(json!({ "name": "Mia", "playlist": pls }));
    let (status, created) = send(
        &app,
        &anna,
        Method::POST,
        "/api/radio/custom-stations",
        given,
    )
    .await;
    assert_eq!(status, 201, "{created}");
    assert_eq!(created["url"], format!("http://radio.test:{port}/live"));
    let both = Some(json!({ "name": "Mia", "playlist": pls, "url": "http://radio.test/" }));
    let (status, _) = send(
        &app,
        &anna,
        Method::POST,
        "/api/radio/custom-stations",
        both,
    )
    .await;
    assert_eq!(status, 422);
    app.stop().await;
}

#[tokio::test]
async fn favorites_are_kept_in_order_and_listens_go_to_the_history() {
    let (app, port) = start().await;
    let (_, anna) = app.user("anna", "user").await;
    let (_, listener) = app.user("luca", "listener").await;
    let given = json!({ "name": "Mia", "url": format!("http://radio.test:{port}/live") });
    let path = "/api/radio/custom-stations";
    let (_, mine) = send(&app, &anna, Method::POST, path, Some(given)).await;
    let mine = mine["id"].as_str().unwrap();
    for id in ["cat", mine] {
        let favorite = format!("/api/radio/favorites/{id}");
        assert_eq!(send(&app, &anna, Method::PUT, &favorite, None).await.0, 204);
    }
    let ids = |list: Value| -> Vec<String> {
        let list = list.as_array().unwrap().iter();
        list.map(|s| s["id"].as_str().unwrap().to_owned()).collect()
    };
    let (_, favorites) = send(&app, &anna, Method::GET, "/api/radio/favorites", None).await;
    assert_eq!(favorites[0]["name"], "Catalogo");
    assert_eq!(favorites[1]["custom"], true);
    assert_eq!(ids(favorites), ["cat", mine]);
    let order = Some(json!({ "stations": [mine] }));
    assert_eq!(
        send(&app, &anna, Method::PUT, "/api/radio/favorites", order)
            .await
            .0,
        204
    );
    let (_, favorites) = send(&app, &anna, Method::GET, "/api/radio/favorites", None).await;
    assert_eq!(ids(favorites), [mine, "cat"]);
    let wrong = Some(json!({ "stations": ["cat", "cat"] }));
    assert_eq!(
        send(&app, &anna, Method::PUT, "/api/radio/favorites", wrong)
            .await
            .0,
        422
    );
    let gone = "/api/radio/favorites/cat";
    assert_eq!(send(&app, &anna, Method::DELETE, gone, None).await.0, 204);
    let (_, favorites) = send(&app, &anna, Method::GET, "/api/radio/favorites", None).await;
    assert_eq!(ids(favorites), [mine]);
    // A listener listens, but keeps no favorites.
    let (status, error) = send(
        &app,
        &listener,
        Method::PUT,
        "/api/radio/favorites/cat",
        None,
    )
    .await;
    assert_eq!(
        (status, error["error"]["code"].clone()),
        (403, json!("listener_readonly"))
    );
    assert_eq!(status_of_stream(&app, &anna, "cat").await, 200);
    assert_eq!(status_of_stream(&app, &anna, mine).await, 200);
    let (_, history) = send(&app, &anna, Method::GET, "/api/radio/history", None).await;
    assert_eq!(ids(history.clone()), [mine, "cat"]);
    assert!(history[0]["started_at"].as_i64().unwrap() > 0);
    app.stop().await;
}

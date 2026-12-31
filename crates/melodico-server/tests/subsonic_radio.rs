//! The radio of the apps on `/rest`: `getInternetRadioStations` with addresses signed
//! with the key of the app, which play without signing in until the key is revoked.

mod common;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::header::CONTENT_TYPE;
use axum::response::IntoResponse;
use axum::routing::get;
use common::TestApp;
use common::subsonic::{call, ids};
use futures_util::stream;
use melodico_core::radio::custom::{self, Fields};
use melodico_media::outbound::Outbound;
use melodico_media::radio::Streams;
use melodico_providers::radio_browser::Clicks;
use melodico_server::Site;
use melodico_server::setup::Setup;
use tokio::net::TcpListener;

/// A fake station at `/live`: zeros, a part every 20 ms, for as long as the listener stays.
async fn station() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let live = || async {
        let parts = stream::unfold((), |()| async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            Some((Ok::<_, Infallible>(Bytes::from_static(&[0; 64])), ()))
        });
        ([(CONTENT_TYPE, "audio/mpeg")], Body::from_stream(parts)).into_response()
    };
    let app = Router::new().route("/live", get(live));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    address
}

/// The app, where the public name `icecast.test` leads to the fake station: the catalog station
/// `s1` plays it.
async fn app() -> TestApp {
    let address = station().await;
    let streams = Streams::with(
        Outbound::resolving("icecast.test", address),
        Outbound::new(true).unwrap(),
    );
    let app = TestApp::start_radio(
        Site::default(),
        Setup::default(),
        streams,
        Clicks::new(None),
    )
    .await;
    sqlx::query(
        "INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, countrycode, \
         country, state, language, tags, codec, bitrate, votes, clickcount, lastcheckok) \
         VALUES ('s1', 'Radio Uno', ?, '', 'https://uno.example', '', 'IT', 'Italy', '', '', '', \
         'MP3', 128, 0, 0, 1)",
    )
    .bind(format!("http://icecast.test:{}/live", address.port()))
    .execute(app.db.write())
    .await
    .unwrap();
    app
}

/// The status of a GET of `url` by a client that never signed in, as an app opens a stream.
async fn status(url: &str) -> u16 {
    reqwest::get(url).await.unwrap().status().as_u16()
}

#[tokio::test]
async fn an_app_plays_its_stations_from_signed_addresses_until_the_key_is_revoked() {
    let app = app().await;
    let (_, client) = app.user("giulia", "user").await;
    let (key_id, key) = app.app_key(&client).await;
    let params = format!("v=1.16.1&c=Symfonium&apiKey={key}");
    let favorite = client
        .put(app.url("/api/radio/favorites/s1"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(favorite.status(), 204);
    // A published personal station of another user, and one not published.
    let (anna, _) = app.user("anna", "user").await;
    let fields = |name: &str| Fields {
        name: name.to_owned(),
        url: "http://icecast.test/live".to_owned(),
        ..Fields::default()
    };
    let casa = custom::create(&app.db, anna, &fields("Casa"))
        .await
        .unwrap();
    custom::create(&app.db, anna, &fields("Privata"))
        .await
        .unwrap();
    assert!(custom::publish(&app.db, &casa.id, true).await.unwrap());

    let found = call(&app, "getInternetRadioStations", &params).await;
    assert_eq!(found["status"], "ok", "{found}");
    let list = &found["internetRadioStations"]["internetRadioStation"];
    assert_eq!(ids(list), ["s1".to_owned(), casa.id.clone()]);
    assert_eq!(list[0]["name"], "Radio Uno");
    assert_eq!(list[0]["homePageUrl"], "https://uno.example");
    assert_eq!(list[1].get("homePageUrl"), None);
    let url = list[0]["streamUrl"].as_str().unwrap().to_owned();
    let prefix = app.url(&format!("/rest/radio/{key_id}/s1?sig="));
    assert!(url.starts_with(&prefix), "{url}");
    assert!(!url.contains(&key), "the key stays out of the address");

    // The signed address plays without signing in.
    let live = reqwest::get(&url).await.unwrap();
    assert_eq!(live.status(), 200);
    assert_eq!(live.headers()["content-type"], "audio/mpeg");
    drop(live);
    // Unsigned, or with the signature of another station: refused.
    assert_eq!(
        status(&app.url(&format!("/rest/radio/{key_id}/s1"))).await,
        403
    );
    let sig = url.rsplit('=').next().unwrap();
    let other = app.url(&format!("/rest/radio/{key_id}/{}?sig={sig}", casa.id));
    assert_eq!(status(&other).await, 403);

    // The key revoked, its addresses stop.
    let revoked = client
        .delete(app.url(&format!("/api/me/app-keys/{key_id}")))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(revoked.status(), 204);
    assert_eq!(status(&url).await, 403);
    let text = melodico_core::metrics::metrics().render(&app.db);
    assert!(text.contains(r#"radio_opens_total{api="subsonic",result="ok"}"#));
    assert!(text.contains(r#"radio_opens_total{api="subsonic",result="denied"}"#));
    assert!(!text.contains(sig));
    app.stop().await;
}

#[tokio::test]
async fn the_apps_manage_no_station() {
    let app = app().await;
    let (_, client) = app.user("giulia", "user").await;
    let (_, key) = app.app_key(&client).await;
    let params = format!("v=1.16.1&c=Symfonium&apiKey={key}");
    for method in [
        "createInternetRadioStation",
        "updateInternetRadioStation",
        "deleteInternetRadioStation",
    ] {
        let answer = call(
            &app,
            method,
            &format!("{params}&id=s1&name=X&streamUrl=http://x"),
        )
        .await;
        assert_eq!(answer["error"]["code"], 50, "{method}: {answer}");
    }
    // In XML too, the list of an app without stations.
    let xml = app
        .get(&format!("/rest/getInternetRadioStations?{params}"))
        .await
        .text()
        .await
        .unwrap();
    assert!(xml.contains("<internetRadioStations"), "{xml}");
    app.stop().await;
}

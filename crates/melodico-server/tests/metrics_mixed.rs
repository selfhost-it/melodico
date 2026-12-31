//! Exercise independent body lifetimes in one registry with three active REST responses.
mod common;
#[path = "common/marker.rs"]
mod marker;

use axum::{Router, body::Body, http::Request, routing::get};
use common::{Launch, TestApp};
use futures_util::StreamExt;
use melodico_core::metrics::metrics;
use melodico_media::{outbound::Outbound, radio::Streams};
use melodico_providers::radio_browser::Clicks;
use tokio::net::TcpListener;
use tower::ServiceExt;

async fn fixture() -> (TestApp, String) {
    let station = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = station.local_addr().unwrap();
    let fake = Router::new()
        .route(
            "/live",
            get(|| async { ([("content-type", "audio/mpeg")], "audio") }),
        )
        .route("/json/url/{uuid}", get(|| async { r#"{"ok":true}"# }));
    tokio::spawn(async move { axum::serve(station, fake).await.unwrap() });
    let streams = Streams::with(
        Outbound::resolving("icecast.test", address),
        Outbound::new(true).unwrap(),
    );
    let clicks = Clicks::new(Some(vec![format!("http://{address}/").parse().unwrap()]));
    let app = TestApp::in_process(Launch {
        radio: Some((streams, clicks)),
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    marker::library_and_book(&app).await;
    sqlx::query(
        "INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, \
         countrycode, country, state, language, tags, codec, bitrate, votes, clickcount, \
         lastcheckok) VALUES ('s1', 'Radio', ?, '', '', '', 'IT', 'Italy', '', '', '', 'MP3', \
         128, 0, 0, 1)",
    )
    .bind(format!("http://icecast.test:{}/live", address.port()))
    .execute(app.db.write())
    .await
    .unwrap();
    let (id, _) = app.user("listener", "user").await;
    let cookie = app.cookie(id, None, None).await;
    (app, cookie)
}

async fn open(router: &Router, path: &str, cookie: &str) -> (Body, usize) {
    let request = Request::get(path)
        .header("cookie", cookie)
        .body(Body::empty())
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), 200);
    let mut stream = response.into_body().into_data_stream();
    let size = stream.next().await.unwrap().unwrap().len();
    assert!(size > 0);
    (Body::from_stream(stream), size)
}

fn check(app: &TestApp, states: [Option<usize>; 3]) {
    let text = metrics().render(&app.db);
    for ((medium, mode), size) in [
        ("music", "original"),
        ("audiobook", "original"),
        ("radio", "live"),
    ]
    .into_iter()
    .zip(states)
    {
        let labels = format!(r#"medium="{medium}",api="rest",mode="{mode}""#);
        let active = usize::from(size.is_none());
        let exact = |name: String| assert!(text.lines().any(|line| line == name), "{name}");
        exact(format!(
            "melodico_audio_streams_active{{{labels}}} {active}"
        ));
        if let Some(n) = size {
            exact(format!(
                r#"melodico_audio_streams_ended_total{{{labels},result="early_close"}} 1"#
            ));
            exact(format!("melodico_audio_bytes_total{{{labels}}} {n}"));
        }
    }
}

#[tokio::test]
async fn closing_radio_does_not_close_music_or_books() {
    let (app, cookie) = fixture().await;
    let router = melodico_server::app(app.state.clone());
    let (music, m) = open(&router, "/api/tracks/1/stream", &cookie).await;
    let (book, b) = open(&router, "/api/audiobooks/1/files/1/stream", &cookie).await;
    let (radio, r) = open(&router, "/api/radio/stations/s1/stream", &cookie).await;
    check(&app, [None, None, None]);
    drop(radio);
    check(&app, [None, None, Some(r)]);
    drop(book);
    check(&app, [None, Some(b), Some(r)]);
    drop(music);
    check(&app, [Some(m), Some(b), Some(r)]);
    app.stop().await;
}

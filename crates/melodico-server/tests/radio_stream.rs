//! The radio streams through the server, against a fake Icecast station.

mod common;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::header::{CONTENT_TYPE, LOCATION};
use axum::http::{HeaderName, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use common::TestApp;
use futures_util::stream;
use melodico_media::outbound::Outbound;
use melodico_media::radio::Streams;
use melodico_providers::radio_browser::Clicks;
use melodico_server::Site;
use melodico_server::setup::Setup;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout};

/// A fake Icecast station that is also a fake radio-browser.
#[derive(Clone, Default)]
struct Station {
    /// The title on air.
    title: Arc<Mutex<String>>,
    /// The streams that ended.
    gone: Arc<AtomicUsize>,
    /// The clicks counted on `/json/url/{uuid}`.
    clicks: Arc<AtomicUsize>,
}

/// Counts a stream that ended.
struct Gone(Arc<AtomicUsize>);

impl Drop for Gone {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// The part `i` of a stream: 16 bytes of audio, then a block of metadata with `title`.
fn part(i: usize, title: &str) -> Vec<u8> {
    let mut part = vec![b'a' + u8::try_from(i % 26).unwrap(); 16];
    let mut meta = format!("StreamTitle='{title}';").into_bytes();
    meta.resize(meta.len().div_ceil(16) * 16, 0);
    part.push(u8::try_from(meta.len() / 16).unwrap());
    part.extend(meta);
    part
}

impl Station {
    /// Serves `/live` (a part every 20 ms, metadata every 16 bytes), `/list.pls` that leads to it,
    /// `/away` that redirects to it on 127.0.0.1, and `/json/url/{uuid}`.
    async fn start(&self) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let station = self.clone();
        let live = move || {
            let station = station.clone();
            async move {
                let gone = Gone(station.gone.clone());
                let parts = stream::unfold((0, gone), move |(i, gone)| {
                    let title = station.title.lock().unwrap().clone();
                    async move {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        Some((
                            Ok::<_, Infallible>(Bytes::from(part(i, &title))),
                            (i + 1, gone),
                        ))
                    }
                });
                let metaint = HeaderName::from_static("icy-metaint");
                (
                    [(CONTENT_TYPE, "audio/mpeg"), (metaint, "16")],
                    Body::from_stream(parts),
                )
                    .into_response()
            }
        };
        let clicks = self.clicks.clone();
        let app = Router::new()
            .route("/live", get(live))
            .route(
                "/list.pls",
                get(|| async { ([(CONTENT_TYPE, "audio/x-scpls")], "File1=live\n") }),
            )
            .route(
                "/away",
                get(move || async move {
                    let local = format!("http://127.0.0.1:{}/live", address.port());
                    (StatusCode::FOUND, [(LOCATION, local)])
                }),
            )
            .route(
                "/json/url/{uuid}",
                get(move || {
                    clicks.fetch_add(1, Ordering::SeqCst);
                    async { "{}" }
                }),
            );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        address
    }
}

/// The app, where the public name `icecast.test` leads to the fake station, with the stations
/// `s1` (a playlist), `s2` (the stream), `lan` (the stream on 127.0.0.1) and `away` (a redirect
/// to it).
async fn app(station: &Station) -> TestApp {
    let address = station.start().await;
    let local = Outbound::new(true).unwrap();
    let streams = Streams::with(Outbound::resolving("icecast.test", address), local);
    let radio_browser = url::Url::parse(&format!("http://{address}/")).unwrap();
    let clicks = Clicks::new(Some(vec![radio_browser]));
    let app = TestApp::start_radio(Site::default(), Setup::default(), streams, clicks).await;
    let port = address.port();
    for (uuid, url) in [
        ("s1", format!("http://icecast.test:{port}/list.pls")),
        ("s2", format!("http://icecast.test:{port}/live")),
        ("lan", format!("http://127.0.0.1:{port}/live")),
        ("away", format!("http://icecast.test:{port}/away")),
    ] {
        sqlx::query(
            "INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, \
             countrycode, country, state, language, tags, codec, bitrate, votes, clickcount, \
             lastcheckok) VALUES (?, 'Radio', ?, '', '', '', 'IT', 'Italy', '', '', '', 'MP3', \
             128, 0, 0, 1)",
        )
        .bind(uuid)
        .bind(url)
        .execute(app.db.write())
        .await
        .unwrap();
    }
    app
}

/// The data of the `radio.title` events of `events`, as they come.
fn titles(mut events: reqwest::Response) -> mpsc::UnboundedReceiver<String> {
    let (sender, receiver) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut text = String::new();
        while let Ok(Some(chunk)) = events.chunk().await {
            text.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(end) = text.find("\n\n") {
                let event: String = text.drain(..end + 2).collect();
                if event.contains("event: radio.title") {
                    let data = event
                        .lines()
                        .find_map(|l| l.strip_prefix("data: "))
                        .unwrap();
                    sender.send(data.to_owned()).ok();
                }
            }
        }
    });
    receiver
}

async fn wait_for(what: &str, check: impl Fn() -> bool) {
    for _ in 0..100 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{what}");
}

async fn listens(app: &TestApp, user: i64) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM radio_history WHERE user_id = ? AND station = 's1'")
        .bind(user)
        .fetch_one(app.db.read())
        .await
        .unwrap()
}

#[tokio::test]
async fn a_station_plays_clean_audio_and_its_title_comes_as_an_event() {
    let station = Station::default();
    *station.title.lock().unwrap() = "One".to_owned();
    let app = app(&station).await;
    let (user, client) = app.user("listener", "listener").await;
    let events = client.get(app.url("/api/events")).send().await.unwrap();
    let mut titles = titles(events);
    let mut live = client
        .get(app.url("/api/radio/stations/s1/stream"))
        .send()
        .await
        .unwrap();
    assert_eq!(live.status(), 200);
    assert_eq!(live.headers()["content-type"], "audio/mpeg");
    assert_eq!(live.headers()["cache-control"], "no-store");
    let mut audio = Vec::new();
    while audio.len() < 48 {
        audio.extend_from_slice(&live.chunk().await.unwrap().unwrap());
    }
    let expected: Vec<u8> = (0..3).flat_map(|i| part(i, "")[..16].to_vec()).collect();
    assert_eq!(audio[..48], expected[..]);
    let first = timeout(Duration::from_secs(2), titles.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first, r#"{"station_id":"s1","title":"One"}"#);
    // A new title reaches the listener within 2 seconds.
    *station.title.lock().unwrap() = "Two - Song".to_owned();
    let changed = Instant::now();
    let reading = tokio::spawn(async move { while let Ok(Some(_)) = live.chunk().await {} });
    let next = timeout(Duration::from_secs(2), titles.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(next, r#"{"station_id":"s1","title":"Two - Song"}"#);
    assert!(changed.elapsed() < Duration::from_secs(2));
    // The listener leaves: the server closes the connection to the station.
    reading.abort();
    let gone = station.gone.clone();
    wait_for("the station still streams", || {
        gone.load(Ordering::SeqCst) == 1
    })
    .await;
    // The listen is noted, the click counted once an hour.
    assert_eq!(listens(&app, user).await, 1);
    let clicks = station.clicks.clone();
    wait_for("no click", || clicks.load(Ordering::SeqCst) == 1).await;
    let again = client
        .get(app.url("/api/radio/stations/s1/stream"))
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 200);
    drop(again);
    assert_eq!(listens(&app, user).await, 2);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(station.clicks.load(Ordering::SeqCst), 1);
    app.stop().await;
}

#[tokio::test]
async fn streams_are_limited_by_the_setting() {
    let station = Station::default();
    let app = app(&station).await;
    sqlx::query("INSERT INTO settings (key, value) VALUES ('radio.max_streams', '1')")
        .execute(app.db.write())
        .await
        .unwrap();
    let (_, client) = app.user("listener", "listener").await;
    let url = app.url("/api/radio/stations/s2/stream");
    let first = client.get(&url).send().await.unwrap();
    assert_eq!(first.status(), 200);
    let busy = client.get(&url).send().await.unwrap();
    assert_eq!(busy.status(), 503);
    let text = melodico_core::metrics::metrics().render(&app.db);
    assert!(text.contains(r#"radio_opens_total{api="rest",result="capacity"}"#));
    assert!(text.contains(r#"radio_open_seconds_count{result="ok"}"#));
    let body: serde_json::Value = busy.json().await.unwrap();
    assert_eq!(body["error"]["code"], "too_many_streams");
    drop(first);
    let gone = station.gone.clone();
    wait_for("the first stream still plays", || {
        gone.load(Ordering::SeqCst) == 1
    })
    .await;
    let mut status = 0;
    for _ in 0..50 {
        status = client.get(&url).send().await.unwrap().status().as_u16();
        if status == 200 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(status, 200);
    app.stop().await;
}

#[tokio::test]
async fn a_stream_needs_the_radio_library_and_a_known_station() {
    let station = Station::default();
    let app = app(&station).await;
    let url = |id: &str| app.url(&format!("/api/radio/stations/{id}/stream"));
    assert_eq!(
        app.client.get(url("s1")).send().await.unwrap().status(),
        401
    );
    let (id, client) = app.user("listener", "listener").await;
    assert_eq!(
        client.get(url("missing")).send().await.unwrap().status(),
        404
    );
    let elsewhere = client.get(url("s1")).header("sec-fetch-site", "same-site");
    assert_eq!(elsewhere.send().await.unwrap().status(), 403);
    sqlx::query("UPDATE users SET lib_radio = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(client.get(url("s1")).send().await.unwrap().status(), 403);
    app.stop().await;
}

#[tokio::test]
async fn a_station_of_the_catalog_cannot_reach_the_local_network() {
    let station = Station::default();
    let app = app(&station).await;
    let (_, client) = app.user("listener", "listener").await;
    for id in ["lan", "away"] {
        let url = app.url(&format!("/api/radio/stations/{id}/stream"));
        let refused = client.get(url).send().await.unwrap();
        assert_eq!(refused.status(), 502, "{id}");
        let body: serde_json::Value = refused.json().await.unwrap();
        assert_eq!(body["error"]["code"], "station_unavailable", "{id}");
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        station.gone.load(Ordering::SeqCst),
        0,
        "the station streamed"
    );
    app.stop().await;
}

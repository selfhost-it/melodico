//! `GET /api/events`: who receives what, many clients, shutdown.

mod common;

use std::time::{Duration, Instant};

use common::TestApp;
use common::sse::{names, open, read_until};
use melodico_core::events::Audience;
use serde_json::{Value, json};

/// The median time of 50 `/healthz` requests.
async fn median_latency(app: &TestApp) -> Duration {
    let mut times = Vec::new();
    for _ in 0..50 {
        let start = Instant::now();
        assert_eq!(app.get("/healthz").await.status(), 200);
        times.push(start.elapsed());
    }
    times.sort();
    times[times.len() / 2]
}

#[tokio::test]
async fn the_stream_needs_a_signed_in_user() {
    let app = TestApp::start().await;
    let response = app.get("/api/events").await;
    assert_eq!(response.status(), 401);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "unauthorized");
    app.stop().await;
}

#[tokio::test]
async fn a_user_receives_neither_admin_events_nor_those_of_others() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    let (listener_id, listener) = app.user("listener", "user").await;
    let (_, other) = app.user("other", "user").await;
    let mut admin = open(&app, &admin).await;
    let mut listener = open(&app, &listener).await;
    let mut other = open(&app, &other).await;
    let events = &app.events;
    events.publish(
        "nowplaying.changed",
        Audience::Admins,
        &json!({ "user": listener_id }),
    );
    events.publish(
        "radio.title",
        Audience::User(listener_id),
        &json!({ "title": "Song" }),
    );
    events.publish("library.changed", Audience::All, &json!({}));
    let admin = read_until(&mut admin, "library.changed").await;
    assert_eq!(names(&admin), ["nowplaying.changed", "library.changed"]);
    let listener = read_until(&mut listener, "library.changed").await;
    assert_eq!(
        listener,
        [
            ("radio.title".to_owned(), r#"{"title":"Song"}"#.to_owned()),
            ("library.changed".to_owned(), "{}".to_owned())
        ]
    );
    let other = read_until(&mut other, "library.changed").await;
    assert_eq!(names(&other), ["library.changed"]);
    app.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_hundred_clients_leave_the_api_as_fast() {
    let app = TestApp::start().await;
    median_latency(&app).await;
    let before = median_latency(&app).await;
    let mut streams = Vec::new();
    for user in 0..100 {
        let (_, client) = app.user(&format!("user{user}"), "user").await;
        streams.push(open(&app, &client).await);
    }
    let events = app.events.clone();
    let publisher = tokio::spawn(async move {
        loop {
            events.publish("library.changed", Audience::All, &json!({ "tracks": 1 }));
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });
    let during = median_latency(&app).await;
    publisher.abort();
    app.events
        .publish("settings.changed", Audience::All, &json!({}));
    for stream in &mut streams {
        read_until(stream, "settings.changed").await;
    }
    assert!(
        during <= before * 3 + Duration::from_millis(5),
        "median {before:?} before, {during:?} with 100 clients"
    );
    drop(streams);
    app.stop().await;
}

#[tokio::test]
async fn an_open_stream_does_not_hold_up_the_shutdown() {
    let app = TestApp::start().await;
    let (_, client) = app.user("giulia", "user").await;
    let mut stream = open(&app, &client).await;
    let start = Instant::now();
    app.stop().await;
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
    // The opening comment may still be unread: the stream ends after it.
    let end = tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            match stream.chunk().await {
                Ok(Some(chunk)) => assert_eq!(&chunk[..], b": ready\n\n"),
                end => return end,
            }
        }
    })
    .await
    .expect("the stream ends");
    assert!(matches!(end, Ok(None)), "{end:?}");
}

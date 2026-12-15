//! `PUT /api/me/now-playing`: the admins hear who plays what, the other users do not, and
//! an entry ends without updates.

mod common;

use std::time::Instant;

use common::TestApp;
use common::library::load;
use common::sse::{names, open, read_until};
use melodico_core::events::Audience;
use melodico_core::now_playing::{Entry, TTL};
use serde_json::{Value, json};

/// Sends `body` to `/api/me/now-playing` from `client`: the status and the error code, if any.
async fn put(app: &TestApp, client: &reqwest::Client, body: Value) -> (u16, Option<String>) {
    let response = client
        .put(app.url("/api/me/now-playing"))
        .header("sec-fetch-site", "same-origin")
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body: Option<Value> = response.json().await.ok();
    (
        status,
        body.and_then(|b| b["error"]["code"].as_str().map(str::to_owned)),
    )
}

/// An entry of `nowplaying.changed`: user, track, state, position.
type Change = (i64, i64, String, i64);

/// The entries of the last `nowplaying.changed` of `stream`.
async fn next_change(stream: &mut reqwest::Response) -> Vec<Change> {
    let events = read_until(stream, "nowplaying.changed").await;
    let data: Value = serde_json::from_str(&events.last().unwrap().1).unwrap();
    let entries = data["entries"].as_array().unwrap();
    entries
        .iter()
        .map(|e| {
            assert_eq!(e["client"], "melodico web");
            assert!(e["updated_at"].as_i64().unwrap() > 0);
            let state = e["state"].as_str().unwrap().to_owned();
            let number = |name: &str| e[name].as_i64().unwrap();
            (
                number("user_id"),
                number("track_id"),
                state,
                number("position_ms"),
            )
        })
        .collect()
}

/// The names of the events of `stream` up to a `library.changed` sent now to everyone.
async fn events_so_far(app: &TestApp, stream: &mut reqwest::Response) -> Vec<String> {
    app.events
        .publish("library.changed", Audience::All, &json!({}));
    let events = read_until(stream, "library.changed").await;
    names(&events).into_iter().map(str::to_owned).collect()
}

#[tokio::test]
async fn the_admins_hear_who_plays_what_and_the_others_do_not() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, admin) = app.user("admin", "admin").await;
    let (anna_id, anna) = app.user("anna", "user").await;
    let mut admins = open(&app, &admin).await;
    let mut annas = open(&app, &anna).await;
    let playing = json!({ "track_id": 1, "state": "playing", "position_ms": 0 });
    assert_eq!(put(&app, &anna, playing).await, (204, None));
    let entry = |state: &str, at| vec![(anna_id, 1, state.to_owned(), at)];
    assert_eq!(next_change(&mut admins).await, entry("playing", 0));
    let paused = json!({ "track_id": 1, "state": "paused", "position_ms": 12_000 });
    assert_eq!(put(&app, &anna, paused).await, (204, None));
    assert_eq!(next_change(&mut admins).await, entry("paused", 12_000));
    // Every 30 seconds the same state: the position changes, the admins hear nothing.
    let again = json!({ "track_id": 1, "state": "paused", "position_ms": 13_000 });
    assert_eq!(put(&app, &anna, again).await, (204, None));
    assert_eq!(events_so_far(&app, &mut admins).await, ["library.changed"]);
    let now = app.state.now_playing.list(Instant::now());
    assert_eq!((now.len(), now[0].position_ms), (1, 13_000));
    assert_eq!(
        put(&app, &anna, json!({ "state": "stopped" })).await,
        (204, None)
    );
    assert_eq!(next_change(&mut admins).await, Vec::<Change>::new());
    let user_events = events_so_far(&app, &mut annas).await;
    assert!(
        !user_events.iter().any(|name| name == "nowplaying.changed"),
        "{user_events:?}"
    );
    app.stop().await;
}

#[tokio::test]
async fn an_entry_without_updates_ends() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, admin) = app.user("admin", "admin").await;
    let (_, listener) = app.user("ivo", "listener").await;
    let mut admins = open(&app, &admin).await;
    let playing = json!({ "track_id": 3, "state": "playing", "position_ms": 1000 });
    assert_eq!(put(&app, &listener, playing).await, (204, None));
    assert_eq!(next_change(&mut admins).await.len(), 1);
    app.state.now_playing.sweep(Instant::now() + TTL);
    assert_eq!(next_change(&mut admins).await, Vec::<Change>::new());
    assert_eq!(
        app.state.now_playing.list(Instant::now()),
        Vec::<Entry>::new()
    );
    app.stop().await;
}

#[tokio::test]
async fn an_invalid_state_is_refused() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    let invalid = Some("invalid_request".to_owned());
    let not_found = Some("not_found".to_owned());
    let cases = [
        (json!({ "state": "playing" }), (422, invalid.clone())),
        (
            json!({ "track_id": 1, "state": "paused", "position_ms": -1 }),
            (422, invalid),
        ),
        (
            json!({ "track_id": 99, "state": "playing" }),
            (404, not_found.clone()),
        ),
        // A missing track.
        (
            json!({ "track_id": 4, "state": "playing" }),
            (404, not_found),
        ),
    ];
    for (body, expected) in cases {
        assert_eq!(put(&app, &anna, body.clone()).await, expected, "{body}");
    }
    let (status, _) = put(&app, &anna, json!({ "track_id": 1, "state": "loud" })).await;
    assert_eq!(status, 422);
    assert_eq!(
        app.state.now_playing.list(Instant::now()),
        Vec::<Entry>::new()
    );
    let stopped = json!({ "state": "stopped" });
    assert_eq!(
        put(&app, &app.client, stopped).await,
        (401, Some("unauthorized".to_owned()))
    );
    app.stop().await;
}

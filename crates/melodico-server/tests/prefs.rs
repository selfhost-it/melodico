//! The preferences of the interface: validated, stored per user, found again on every device.

mod common;

use common::TestApp;
use serde_json::{Value, json};

async fn put(app: &TestApp, client: &reqwest::Client, body: &Value) -> reqwest::Response {
    client
        .put(app.url("/api/me/prefs"))
        .header("sec-fetch-site", "same-origin")
        .json(body)
        .send()
        .await
        .unwrap()
}

async fn get(app: &TestApp, client: &reqwest::Client) -> Value {
    let response = client.get(app.url("/api/me/prefs")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

#[tokio::test]
async fn preferences_follow_the_user_on_every_device() {
    let app = TestApp::start().await;
    let (id, laptop) = app.user("giulia", "user").await;
    let phone = app.session(id, None, None).await;
    let (_, marco) = app.user("marco", "user").await;
    let defaults = get(&app, &laptop).await;
    assert_eq!(defaults["accent"], "#C6F432");
    assert_eq!(defaults["ambient"], true);
    assert_eq!(defaults["book_view"], "grid");
    assert_eq!(defaults["stream_quality"], "original");
    assert_eq!(defaults["replay_gain"], "album");
    assert_eq!(defaults["gapless"], true);
    assert_eq!(defaults["crossfade"], 0);
    assert_eq!(defaults["listening_stats"], true);
    assert_eq!(defaults["listening_stats_off_at"], Value::Null);
    assert_eq!(defaults["book_speed"], 1.0);
    assert_eq!(defaults["book_skip_back"], 15);
    assert_eq!(defaults["book_skip_forward"], 30);
    assert_eq!(defaults["book_auto_finish"], true);

    let mine = json!({
        "accent": "#FF6A3D",
        "cover_size": "large",
        "album_view": "list",
        "album_favorites_first": true,
        "artist_view": "list",
        "book_view": "list",
        "tracks_columns": ["album", "year"],
        "language": "it",
        "nav_collapsed": true,
        "ambient": false,
        "stream_quality": "320",
        "replay_gain": "track",
        "gapless": false,
        "crossfade": 6,
        "listening_stats": true,
        "listening_stats_off_at": null,
        "book_speed": 1.2,
        "book_skip_back": 30,
        "book_skip_forward": 60,
        "book_auto_finish": false,
    });
    let response = put(&app, &laptop, &mine).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.json::<Value>().await.unwrap(), mine);
    assert_eq!(get(&app, &phone).await, mine);
    assert_eq!(get(&app, &marco).await, defaults);

    let response = put(&app, &laptop, &json!({ "accent": "#8C9BFF" })).await;
    let replaced: Value = response.json().await.unwrap();
    assert_eq!(replaced["accent"], "#8C9BFF");
    assert_eq!(
        replaced["cover_size"], "medium",
        "a key left out takes its default"
    );
    app.stop().await;
}

#[tokio::test]
async fn unknown_keys_and_values_are_refused() {
    let app = TestApp::start().await;
    let (_, client) = app.user("giulia", "user").await;
    put(&app, &client, &json!({ "accent": "#2FD3C6" })).await;
    for bad in [
        json!({ "volume": 0.5 }),
        json!({ "replay_gain": "loud" }),
        json!({ "gapless": 1 }),
        json!({ "crossfade": 5 }),
        json!({ "crossfade": "3" }),
        json!({ "stream_quality": "192" }),
        json!({ "stream_quality": 128 }),
        json!({ "listening_stats": 0 }),
        json!({ "book_speed": 1.25 }),
        json!({ "book_speed": "1.5" }),
        json!({ "book_skip_back": 20 }),
        json!({ "book_skip_forward": 20 }),
        json!({ "book_skip_back": 60 }),
        json!({ "book_skip_forward": 10 }),
        json!({ "book_auto_finish": 1 }),
        json!({ "accent": "red" }),
        json!({ "tracks_columns": ["album", "album"] }),
        json!({ "language": "de" }),
        json!({ "book_view": "table" }),
    ] {
        let response = put(&app, &client, &bad).await;
        assert_eq!(response.status(), 422, "{bad}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["code"], "invalid_request", "{bad}");
    }
    assert_eq!(
        get(&app, &client).await["accent"],
        "#2FD3C6",
        "nothing changed"
    );
    app.stop().await;
}

#[tokio::test]
async fn preferences_need_a_signed_in_user() {
    let app = TestApp::start().await;
    assert_eq!(app.get("/api/me/prefs").await.status(), 401);
    let response = put(&app, &app.client, &json!({})).await;
    assert_eq!(response.status(), 401);
    app.stop().await;
}

#[tokio::test]
async fn only_the_server_sets_the_time_listening_stats_stopped() {
    let app = TestApp::start().await;
    let (_, client) = app.user("anna", "user").await;
    let mut prefs =
        json!({"stream_quality": "128", "listening_stats": false, "listening_stats_off_at": 1});
    let start = common::now();
    let saved: Value = put(&app, &client, &prefs).await.json().await.unwrap();
    let off = saved["listening_stats_off_at"].as_i64().unwrap();
    assert!((start..=common::now()).contains(&off));
    assert_eq!(saved["stream_quality"], "128");
    assert_eq!(get(&app, &client).await, saved);

    prefs["listening_stats_off_at"] = Value::Null;
    let again: Value = put(&app, &client, &prefs).await.json().await.unwrap();
    assert_eq!(again, saved);
    prefs["listening_stats"] = true.into();
    prefs["listening_stats_off_at"] = off.into();
    let on: Value = put(&app, &client, &prefs).await.json().await.unwrap();
    assert_eq!(on["listening_stats_off_at"], Value::Null);
    assert_eq!(get(&app, &client).await, on);
    app.stop().await;
}

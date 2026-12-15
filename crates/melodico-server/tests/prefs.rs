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

    let mine = json!({
        "accent": "#FF6A3D",
        "cover_size": "large",
        "album_view": "list",
        "artist_view": "list",
        "tracks_columns": ["album", "year"],
        "language": "it",
        "nav_collapsed": true,
        "ambient": false,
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
        json!({ "accent": "red" }),
        json!({ "tracks_columns": ["album", "album"] }),
        json!({ "language": "de" }),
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

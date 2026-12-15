//! The play queue: saved per user, found again on another device, refused when it does not
//! hold together, and saved by `sendBeacon` (POST) as by PUT.

mod common;

use common::TestApp;
use common::library::load;
use serde_json::{Value, json};

async fn save(
    app: &TestApp,
    client: &reqwest::Client,
    method: reqwest::Method,
    body: &Value,
) -> reqwest::Response {
    client
        .request(method, app.url("/api/me/queue"))
        .header("sec-fetch-site", "same-origin")
        .json(body)
        .send()
        .await
        .unwrap()
}

async fn get(app: &TestApp, client: &reqwest::Client) -> Value {
    let response = client.get(app.url("/api/me/queue")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

fn ids(queue: &Value) -> Vec<i64> {
    queue["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn the_queue_follows_the_user_on_every_device() {
    use reqwest::Method as M;
    let app = TestApp::start().await;
    load(&app.db).await;
    let (id, laptop) = app.user("giulia", "listener").await;
    let phone = app.session(id, None, None).await;
    let (_, marco) = app.user("marco", "user").await;
    let empty = get(&app, &laptop).await;
    assert_eq!(ids(&empty), Vec::<i64>::new());
    assert_eq!(empty["changed_by"], Value::Null);

    let queue = json!({ "track_ids": [3, 1, 4, 2], "current_index": 1, "position_ms": 42_000 });
    assert_eq!(save(&app, &laptop, M::PUT, &queue).await.status(), 204);
    let found = get(&app, &phone).await;
    assert_eq!(ids(&found), [3, 1, 2], "track 4 is missing");
    assert_eq!(found["current_index"], 1);
    assert_eq!(found["position_ms"], 42_000);
    assert_eq!(found["changed_by"], "melodico web");
    assert_eq!(found["tracks"][1]["title"], "So What");
    assert_eq!(ids(&get(&app, &marco).await), Vec::<i64>::new());

    let closing = json!({ "track_ids": [2], "current_index": 0, "position_ms": 1_000 });
    assert_eq!(save(&app, &phone, M::POST, &closing).await.status(), 204);
    assert_eq!(ids(&get(&app, &laptop).await), [2]);
    app.stop().await;
}

#[tokio::test]
async fn a_queue_that_does_not_hold_together_is_refused() {
    use reqwest::Method as M;
    let app = TestApp::start().await;
    let (_, client) = app.user("giulia", "user").await;
    for bad in [
        json!({ "track_ids": [1], "current_index": 1, "position_ms": 0 }),
        json!({ "track_ids": [1], "current_index": 0, "position_ms": -1 }),
        json!({ "track_ids": [1], "current_index": 0, "position_ms": 0, "shuffle": true }),
        json!({ "track_ids": "1", "current_index": 0, "position_ms": 0 }),
    ] {
        let response = save(&app, &client, M::PUT, &bad).await;
        assert_eq!(response.status(), 422, "{bad}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["code"], "invalid_request", "{bad}");
    }
    app.stop().await;
}

#[tokio::test]
async fn the_queue_needs_a_signed_in_user() {
    let app = TestApp::start().await;
    assert_eq!(app.get("/api/me/queue").await.status(), 401);
    let body = json!({ "track_ids": [], "current_index": 0, "position_ms": 0 });
    let response = save(&app, &app.client, reqwest::Method::PUT, &body).await;
    assert_eq!(response.status(), 401);
    app.stop().await;
}

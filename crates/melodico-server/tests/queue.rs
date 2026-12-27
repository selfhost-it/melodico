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
async fn a_page_left_behind_does_not_take_the_queue_back_on_its_own() {
    use reqwest::Method as M;
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, client) = app.user("giulia", "user").await;
    let queue = |track: i64| json!({ "track_ids": [track], "current_index": 0, "position_ms": 0 });
    let page = |id: i64, automatic: bool, track: i64| {
        let mut body = queue(track);
        body["client_id"] = id.into();
        body["automatic"] = automatic.into();
        body
    };
    let (laptop, phone) = (42, 43);
    // Each save, and the track the server keeps after it.
    for (method, body, kept) in [
        (M::PUT, page(laptop, false, 1), 1),
        // The next track, on the page used last.
        (M::PUT, page(laptop, true, 2), 2),
        (M::PUT, page(phone, false, 3), 3),
        // The laptop wakes up: the track ends, or its page closes.
        (M::PUT, page(laptop, true, 1), 3),
        (M::POST, page(laptop, true, 1), 3),
        // Play there counts again, and leaves the phone behind.
        (M::PUT, page(laptop, false, 1), 1),
        (M::POST, page(phone, true, 3), 1),
        // A page of an older version saves as before.
        (M::PUT, queue(2), 2),
        (M::PUT, page(laptop, true, 1), 2),
    ] {
        let saved = save(&app, &client, method, &body).await;
        assert_eq!(saved.status(), 204, "{body}");
        assert_eq!(ids(&get(&app, &client).await), [kept], "{body}");
    }
    app.stop().await;
}

#[tokio::test]
async fn a_late_choice_cannot_replace_the_newer_queue_of_the_same_page() {
    use reqwest::Method as M;
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, client) = app.user("giulia", "user").await;
    let page = |id: i64, sequence: i64, automatic: bool, track: i64| {
        json!({"track_ids": [track], "current_index": 0, "position_ms": 0,
               "client_id": id, "sequence": sequence, "automatic": automatic})
    };
    for (method, body, kept) in [
        // Two quick choices arrive in reverse order. Then the user switches devices.
        (M::PUT, page(42, 3, false, 3), 3),
        (M::PUT, page(42, 2, false, 2), 3),
        (M::PUT, page(43, 1, false, 1), 1),
        (M::PUT, page(42, 1, false, 2), 1),
        // A beacon outruns a PUT. Neither that PUT nor an older automatic save can undo it.
        (M::POST, page(42, 6, false, 2), 2),
        (M::PUT, page(42, 5, false, 3), 2),
        (M::POST, page(42, 4, true, 1), 2),
        (M::POST, page(42, 6, true, 1), 2),
        (M::PUT, page(42, 7, true, 3), 3),
        // A pause outruns Play. Only the automatic retry after Play can save its new point.
        (M::PUT, page(43, 2, false, 1), 1),
        (M::PUT, page(42, 9, true, 3), 1),
        (M::PUT, page(42, 8, false, 2), 2),
        (M::PUT, page(42, 10, true, 3), 3),
    ] {
        assert_eq!(save(&app, &client, method, &body).await.status(), 204);
        assert_eq!(ids(&get(&app, &client).await), [kept], "{body}");
    }
    for id in 44..54 {
        let saved = save(&app, &client, M::PUT, &page(id, 1, false, 1)).await;
        assert_eq!(saved.status(), 204);
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM queue_save_order")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(count, 8);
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

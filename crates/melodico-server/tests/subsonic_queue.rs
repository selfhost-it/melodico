//! The play queue and the scan in the apps on `/rest`: a queue saved in an app comes back
//! in the web app and the other way round, by song or by index, and a scan needs its permission.

mod common;

use std::time::{Duration, Instant};

use common::subsonic::{app_of, call, ids};
use common::{TestApp, library};
use serde_json::{Value, json};

/// The answer of `method` with `query` for the app of `params`, which must be ok.
async fn ok(app: &TestApp, params: &str, method: &str, query: &str) -> Value {
    let answer = call(app, method, &format!("{params}&{query}")).await;
    assert_eq!(answer["status"], "ok", "{method} {query}: {answer}");
    answer
}

/// The error code of `method` with `query` for the app of `params`.
async fn code(app: &TestApp, params: &str, method: &str, query: &str) -> Value {
    let answer = call(app, method, &format!("{params}&{query}")).await;
    answer["error"]["code"].clone()
}

/// The queue as the web app of `client` reads it: track ids, current index, position, client.
async fn web_queue(app: &TestApp, client: &reqwest::Client) -> (Vec<i64>, i64, i64, Value) {
    let response = client.get(app.url("/api/me/queue")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let queue: Value = response.json().await.unwrap();
    let tracks = queue["tracks"].as_array().unwrap();
    let ids = tracks.iter().map(|t| t["id"].as_i64().unwrap()).collect();
    let number = |name: &str| queue[name].as_i64().unwrap();
    (
        ids,
        number("current_index"),
        number("position_ms"),
        queue["changed_by"].clone(),
    )
}

#[tokio::test]
async fn a_queue_saved_in_an_app_comes_back_in_the_web_app() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, web) = app.user("giulia", "listener").await;
    let (_, key) = app.app_key(&web).await;
    let giulia = format!("v=1.16.1&c=Symfonium&apiKey={key}");
    assert_eq!(
        ok(&app, &giulia, "getPlayQueue", "").await.get("playQueue"),
        None,
        "nothing before a queue is saved"
    );
    let query = "id=tr-3&id=tr-1&id=tr-2&current=tr-1&position=42000";
    ok(&app, &giulia, "savePlayQueue", query).await;
    assert_eq!(
        web_queue(&app, &web).await,
        (vec![3, 1, 2], 1, 42_000, json!("Symfonium"))
    );
    // A browser that still plays its own queue does not save over the one of the app.
    let playing = json!({
        "track_ids": [2], "current_index": 0, "position_ms": 0, "client_id": 42, "automatic": true
    });
    let ignored = web
        .put(app.url("/api/me/queue"))
        .header("sec-fetch-site", "same-origin")
        .json(&playing)
        .send()
        .await
        .unwrap();
    assert_eq!(ignored.status(), 204);
    assert_eq!(web_queue(&app, &web).await.0, [3, 1, 2]);
    // A song twice: only the index tells which one plays.
    let query = "id=tr-1&id=tr-3&id=tr-1&currentIndex=2&position=5";
    ok(&app, &giulia, "savePlayQueueByIndex", query).await;
    assert_eq!(
        web_queue(&app, &web).await,
        (vec![1, 3, 1], 2, 5, json!("Symfonium"))
    );
    let found = ok(&app, &giulia, "getPlayQueueByIndex", "").await;
    assert_eq!(found["playQueueByIndex"]["currentIndex"], 2);
    // No song empties the queue.
    ok(&app, &giulia, "savePlayQueue", "").await;
    assert_eq!(web_queue(&app, &web).await.0, Vec::<i64>::new());
    let empty = ok(&app, &giulia, "getPlayQueue", "").await["playQueue"].clone();
    assert_eq!(
        (&empty["entry"], &empty["current"]),
        (&json!([]), &Value::Null)
    );
    app.stop().await;
}

#[tokio::test]
async fn a_queue_saved_in_the_web_app_comes_back_in_an_app() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, web) = app.user("giulia", "user").await;
    let (_, key) = app.app_key(&web).await;
    let giulia = format!("v=1.16.1&c=Symfonium&apiKey={key}");
    let queue = json!({ "track_ids": [3, 1, 4, 2], "current_index": 1, "position_ms": 42_000 });
    let saved = web
        .put(app.url("/api/me/queue"))
        .header("sec-fetch-site", "same-origin")
        .json(&queue)
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), 204);
    let found = ok(&app, &giulia, "getPlayQueue", "").await["playQueue"].clone();
    assert_eq!(
        ids(&found["entry"]),
        ["tr-3", "tr-1", "tr-2"],
        "track 4 is missing"
    );
    for (field, value) in [
        ("current", json!("tr-1")),
        ("position", json!(42_000)),
        ("username", json!("giulia")),
        ("changedBy", json!("melodico web")),
    ] {
        assert_eq!(found[field], value, "{field}: {found}");
    }
    assert!(found["changed"].as_str().unwrap().ends_with('Z'), "{found}");
    assert_eq!(found["entry"][1]["title"], "So What");
    let by_index = ok(&app, &giulia, "getPlayQueueByIndex", "").await;
    assert_eq!(by_index["playQueueByIndex"]["currentIndex"], 1);
    app.stop().await;
}

#[tokio::test]
async fn a_queue_that_does_not_hold_together_is_refused() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, giulia) = app_of(&app, "giulia", "user").await;
    for (method, query, expected) in [
        ("savePlayQueue", "id=tr-1", 10),
        ("savePlayQueue", "id=tr-1&current=tr-3", 10),
        ("savePlayQueue", "id=tr-1&current=al-1", 70),
        ("savePlayQueue", "id=al-1&current=tr-1", 70),
        ("savePlayQueue", "id=tr-1&current=tr-1&position=-1", 0),
        ("savePlayQueue", "id=tr-1&current=tr-1&position=x", 0),
        ("savePlayQueueByIndex", "id=tr-1", 10),
        ("savePlayQueueByIndex", "id=tr-1&currentIndex=1", 10),
        ("savePlayQueueByIndex", "id=tr-1&currentIndex=-1", 10),
    ] {
        assert_eq!(
            code(&app, &giulia, method, query).await,
            expected,
            "{method} {query}"
        );
    }
    assert_eq!(
        ok(&app, &giulia, "getPlayQueue", "").await.get("playQueue"),
        None,
        "nothing saved"
    );
    app.stop().await;
}

/// `scanStatus` of `getScanStatus` for the app of `params`.
async fn scan_status(app: &TestApp, params: &str) -> Value {
    ok(app, params, "getScanStatus", "").await["scanStatus"].clone()
}

#[tokio::test]
async fn a_scan_needs_its_permission() {
    let app = TestApp::start().await;
    let (_, admin) = app_of(&app, "anna", "admin").await;
    let (_, giulia) = app_of(&app, "giulia", "user").await;
    let idle = json!({ "scanning": false, "count": 0 });
    assert_eq!(scan_status(&app, &giulia).await, idle);
    assert_eq!(code(&app, &giulia, "startScan", "").await, 50);
    let started = ok(&app, &admin, "startScan", "").await;
    assert!(started["scanStatus"]["scanning"].is_boolean(), "{started}");
    // The music folder of the test app does not exist: the scan ends at once, with no file.
    let begin = Instant::now();
    while scan_status(&app, &giulia).await["scanning"] == true {
        assert!(begin.elapsed() < Duration::from_secs(10), "the scan ends");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(scan_status(&app, &giulia).await, idle);
    let last: String = sqlx::query_scalar("SELECT state FROM jobs WHERE kind = 'scan'")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(last, "failed");
    app.stop().await;
}

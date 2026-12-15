//! The smart playlists over HTTP: rules checked when saved, computed when the playlist
//! opens, a page at a time, and the preview while they are edited.

mod common;

use common::TestApp;
use common::library::{load, rate};
use reqwest::Method as M;
use serde_json::{Value, json};

/// Sends `method` `path` with `body` from `client`: the status and the body.
async fn send(
    app: &TestApp,
    client: &reqwest::Client,
    method: M,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let mut request = client
        .request(method, app.url(path))
        .header("sec-fetch-site", "same-origin");
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

/// Rules matching all of `rules`, by title.
fn smart(rules: Value) -> Value {
    let mut smart = json!({ "v": 1, "match": "all", "order": "title" });
    smart["rules"] = rules;
    smart
}

/// The track ids of a page.
fn ids(page: &Value) -> Vec<i64> {
    let entries = page["tracks"].as_array().unwrap();
    entries
        .iter()
        .map(|e| e["track_id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn a_smart_playlist_is_saved_with_valid_rules_and_computed_when_it_opens() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna_id, anna) = app.user("anna", "user").await;
    let old = smart(json!([
        { "field": "genre", "op": "is", "value": 1 },
        { "field": "year", "op": "eq", "value": 1800 }
    ]));
    let body = json!({ "name": "Old", "smart": old });
    let (status, refused) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (422, &json!("invalid_rules"))
    );
    let problem = json!([{ "rule": 1, "message": "a year goes from 1950 to this year" }]);
    assert_eq!(refused["error"]["details"], problem);

    let jazz = smart(json!([{ "field": "genre", "op": "is", "value": 1 }]));
    let body = json!({ "name": "Jazz", "smart": jazz });
    let (status, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!((status, &page["kind"]), (201, &json!("smart")));
    assert_eq!(page["smart"]["rules"], jazz["rules"]);
    assert_eq!(
        ids(&page),
        [2, 3, 1],
        "by title; the missing track is left out"
    );
    assert_eq!(
        (&page["track_count"], &page["duration_ms"]),
        (&json!(3), &json!(1_500_000))
    );
    let (_, list) = send(&app, &anna, M::GET, "/api/playlists", None).await;
    let listed = (&list[0]["track_count"], &list[0]["duration_ms"]);
    assert_eq!(
        listed,
        (&json!(3), &json!(1_500_000)),
        "the list counts them too"
    );

    let id = page["id"].as_i64().unwrap();
    let path = format!("/api/playlists/{id}");
    let (_, window) = send(
        &app,
        &anna,
        M::GET,
        &format!("{path}?offset=1&limit=1"),
        None,
    )
    .await;
    assert_eq!(
        (ids(&window), &window["tracks"][0]["position"]),
        (vec![3], &json!(1))
    );
    assert_eq!(window["track_count"], 3);
    let (status, _) = send(&app, &anna, M::GET, &format!("{path}?limit=501"), None).await;
    assert_eq!(status, 422);

    rate(&app.db, anna_id, "track", 1, 5).await;
    let top = smart(json!([{ "field": "rating", "op": "gte", "value": 4 }]));
    let (status, _) = send(&app, &anna, M::PATCH, &path, Some(json!({ "smart": top }))).await;
    assert_eq!(status, 204);
    assert_eq!(ids(&send(&app, &anna, M::GET, &path, None).await.1), [1]);
    let (status, body) = send(&app, &anna, M::PATCH, &path, Some(json!({ "smart": old }))).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (422, &json!("invalid_rules"))
    );

    let body = json!({ "name": "Manual" });
    let (_, manual) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(manual["smart"], Value::Null);
    let path = format!("/api/playlists/{}", manual["id"]);
    let (status, body) = send(&app, &anna, M::PATCH, &path, Some(json!({ "smart": jazz }))).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (422, &json!("invalid_request"))
    );
    app.stop().await;
}

#[tokio::test]
async fn the_preview_counts_the_tracks_of_each_rule_and_suggests_a_name() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna_id, anna) = app.user("anna", "user").await;
    rate(&app.db, anna_id, "track", 3, 4).await;
    let rules = smart(json!([
        { "field": "genre", "op": "is", "value": 1 },
        { "field": "rating", "op": "gte", "value": 4 }
    ]));
    let (status, preview) = send(&app, &anna, M::POST, "/api/smart/preview", Some(rules)).await;
    assert_eq!(status, 200);
    let counts = (&preview["total"], &preview["matched"], &preview["hits"]);
    assert_eq!(counts, (&json!(1), &json!(1), &json!([3, 1])));
    assert_eq!(preview["duration_ms"], 600_000);
    assert_eq!(preview["tracks"][0]["title"], "Sinnerman");
    let name = json!({ "it": "Jazz da 4 stelle", "en": "Jazz, 4 stars and up" });
    assert_eq!(preview["name"], name);

    let jazz = smart(json!([{ "field": "genre", "op": "is", "value": 1 }]));
    let path = "/api/smart/preview?offset=1&limit=1";
    let (_, window) = send(&app, &anna, M::POST, path, Some(jazz.clone())).await;
    let titles: Vec<&Value> = window["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["id"])
        .collect();
    assert_eq!(
        (titles, &window["total"]),
        (vec![&json!(3)], &json!(3)),
        "the second by title"
    );
    let path = "/api/smart/preview?limit=501";
    let (status, _) = send(&app, &anna, M::POST, path, Some(jazz.clone())).await;
    assert_eq!(status, 422);

    let mut shuffled = smart(json!([]));
    shuffled["order"] = json!("random");
    let body = json!({ "name": "Shuffled", "smart": shuffled });
    let (_, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    let path = format!("/api/smart/preview?playlist={}", page["id"]);
    let (_, preview) = send(&app, &anna, M::POST, &path, Some(shuffled)).await;
    let shown: Vec<i64> = preview["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_i64().unwrap())
        .collect();
    assert_eq!(shown, ids(&page), "the order a caso of the playlist today");

    let unknown = smart(json!([{ "field": "mood", "op": "is", "value": "calm" }]));
    let (status, body) = send(&app, &anna, M::POST, "/api/smart/preview", Some(unknown)).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (422, &json!("invalid_rules"))
    );
    assert_eq!(body["error"]["details"][0]["message"], "unknown field");
    app.stop().await;
}

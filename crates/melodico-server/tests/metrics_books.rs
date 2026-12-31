//! Isolate aggregate metrics from other requests in the test process.
mod common;
#[path = "audiobooks/fixture.rs"]
mod fixture;

use fixture::{STREAM, api, media, start};
use melodico_core::metrics::metrics;
use serde_json::Value;

#[tokio::test]
async fn book_operations_keep_only_bounded_technical_outcomes() {
    let (app, router, cookie) = start().await;
    api(&router, &cookie, "GET", STREAM, Value::Null, 404).await;
    api(
        &router,
        &cookie,
        "GET",
        "/api/audiobooks/2/files/1/stream",
        Value::Null,
        404,
    )
    .await;
    media(&app).await;
    api(
        &router,
        &cookie,
        "GET",
        &format!("{STREAM}?quality=128&offset=-1"),
        Value::Null,
        422,
    )
    .await;
    let text = metrics().render(&app.db);
    for reason in ["unreadable", "missing", "invalid_offset"] {
        assert!(
            text.contains(&format!(
                r#"melodico_audiobook_media_errors_total{{reason="{reason}"}} 1"#
            )),
            "{reason}"
        );
    }
    let path = "/api/audiobooks/1/progress";
    fixture::get(&router, &cookie, "/api/audiobooks/1").await;
    for (client, seq, automatic, status) in [
        (7, 1, false, 200),
        (7, 2, true, 200),
        (7, 2, true, 200),
        (9, 1, false, 200),
        (7, 3, true, 204),
    ] {
        let body = serde_json::json!({"position_ms":1500,"order":{"client_id":client,"sequence":seq,"automatic":automatic}});
        api(&router, &cookie, "PUT", path, body, status).await;
    }
    fixture::save(&router, &cookie, 1, 24000).await;
    api(&router, &cookie, "DELETE", path, Value::Null, 204).await;
    let replay = serde_json::json!({"position_ms":1500,"order":{"client_id":9,"sequence":1}});
    api(&router, &cookie, "PUT", path, replay, 404).await;
    let fallback = serde_json::json!({"position_ms":1700,"file":{"id":999,"position_ms":100}});
    let saved = api(&router, &cookie, "PUT", path, fallback, 200).await;
    assert_eq!(saved["position_ms"], 1700);
    let text = metrics().render(&app.db);
    for (op, result, count) in [
        ("read", "accepted", 1),
        ("save_explicit", "accepted", 2),
        ("save_explicit", "stale", 1),
        ("save_explicit", "file_fallback", 1),
        ("save_auto", "accepted", 1),
        ("save_auto", "stale", 1),
        ("save_auto", "other_device", 1),
        ("finish", "accepted", 1),
        ("reset", "accepted", 1),
    ] {
        assert!(
            text.contains(&format!(
                r#"melodico_audiobook_progress_total{{operation="{op}",result="{result}"}} {count}"#
            )),
            "{op} {result}"
        );
    }
    bookmarks(&app, &router, &cookie).await;
    app.stop().await;
}

async fn bookmarks(app: &common::TestApp, router: &axum::Router, cookie: &str) {
    let marks = "/api/audiobooks/1/bookmarks";
    let note = "private-note-903842";
    let body = serde_json::json!({"position_ms":1000,"note":note});
    let created = api(router, cookie, "POST", marks, body, 201).await;
    let item = format!("{marks}/{}", created["id"]);
    fixture::get(router, cookie, marks).await;
    api(
        router,
        cookie,
        "PATCH",
        &item,
        serde_json::json!({"note":null}),
        200,
    )
    .await;
    api(router, cookie, "DELETE", &item, Value::Null, 204).await;
    api(router, cookie, "DELETE", &item, Value::Null, 404).await;
    let key = api(
        router,
        cookie,
        "POST",
        "/api/me/app-keys",
        serde_json::json!({"name":"private-device-2384"}),
        201,
    )
    .await;
    let key = key["key"].as_str().unwrap();
    for method in [
        "createBookmark&id=bf-2&position=250",
        "deleteBookmark&id=bf-4",
        "getBookmarks",
    ] {
        let (name, params) = method.split_once('&').unwrap_or((method, ""));
        let path = format!("/rest/{name}?v=1.16.1&c=Reader&apiKey={key}&f=json&{params}");
        fixture::get(router, cookie, &path).await;
    }
    let text = metrics().render(&app.db);
    for value in [
        key,
        note,
        "private-device-2384",
        "The Lighthouse",
        "Northern Tales",
    ] {
        assert!(!text.contains(value));
    }
    for (api, op, result) in [
        ("rest", "read", "ok"),
        ("rest", "create", "ok"),
        ("rest", "update", "ok"),
        ("rest", "delete", "ok"),
        ("rest", "delete", "missing"),
        ("subsonic", "create", "ok"),
        ("subsonic", "delete", "conflict"),
        ("subsonic", "read", "ok"),
    ] {
        assert!(text.contains(&format!(r#"melodico_bookmark_operations_total{{api="{api}",operation="{op}",result="{result}"}} 1"#)), "{api} {op} {result}");
    }
}

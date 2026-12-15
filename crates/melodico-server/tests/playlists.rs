//! The playlists over HTTP: what each role may do, the tracks in order, and a playlist
//! shared read-only with the other users.

mod common;

use common::TestApp;
use common::library::load;
use melodico_core::events::Audience;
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

/// The error code of an answer.
fn code(answer: &(u16, Value)) -> (u16, &str) {
    (answer.0, answer.1["error"]["code"].as_str().unwrap_or(""))
}

/// The track ids of a playlist page, by position.
fn tracks(page: &Value) -> Vec<i64> {
    let entries = page["tracks"].as_array().unwrap();
    for (i, entry) in entries.iter().enumerate() {
        assert_eq!(entry["position"], i);
    }
    entries
        .iter()
        .map(|e| e["track_id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn the_owner_builds_a_playlist_and_puts_its_tracks_in_order() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    let body = json!({ "name": "In macchina", "description": "Road" });
    let (status, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(status, 201);
    assert_eq!(
        (&page["name"], &page["mine"]),
        (&json!("In macchina"), &json!(true))
    );
    let id = page["id"].as_i64().unwrap();
    let at = |rest: &str| format!("/api/playlists/{id}{rest}");
    let steps = [
        (M::POST, at("/tracks"), Some(json!({ "tracks": [1, 2, 3] }))),
        (
            M::POST,
            at("/tracks"),
            Some(json!({ "tracks": [1], "position": 0 })),
        ),
        (M::POST, at("/move"), Some(json!({ "from": 3, "to": 1 }))),
        (M::DELETE, at("/tracks/0"), None),
        (M::PATCH, at(""), Some(json!({ "name": "Domenica" }))),
    ];
    for (method, path, body) in steps {
        assert_eq!(
            send(&app, &anna, method, &path, body).await.0,
            204,
            "{path}"
        );
    }
    let (status, page) = send(&app, &anna, M::GET, &at(""), None).await;
    assert_eq!(status, 200);
    assert_eq!(tracks(&page), [3, 1, 2]);
    assert_eq!(page["name"], "Domenica");
    assert_eq!(page["duration_ms"], 540_000 + 360_000 + 600_000);
    assert_eq!(page["tracks"][0]["track"]["title"], "Sinnerman");
    let (_, list) = send(&app, &anna, M::GET, "/api/playlists", None).await;
    assert_eq!(list[0]["track_count"], 3);
    let refused = [
        (
            M::POST,
            at("/tracks"),
            json!({ "tracks": [4] }),
            (404, "not_found"),
        ),
        (
            M::POST,
            at("/tracks"),
            json!({ "tracks": [] }),
            (422, "invalid_request"),
        ),
        (
            M::POST,
            at("/move"),
            json!({ "from": 0, "to": 3 }),
            (422, "invalid_request"),
        ),
        (
            M::PATCH,
            at(""),
            json!({ "name": " " }),
            (422, "invalid_request"),
        ),
        (
            M::PATCH,
            at(""),
            json!({ "owner_id": 2 }),
            (422, "invalid_request"),
        ),
    ];
    for (method, path, body, expected) in refused {
        let answer = send(&app, &anna, method, &path, Some(body)).await;
        assert_eq!(code(&answer), expected, "{path}");
    }
    let past_the_end = send(&app, &anna, M::DELETE, &at("/tracks/3"), None).await;
    assert_eq!(code(&past_the_end), (422, "invalid_request"));
    assert_eq!(send(&app, &anna, M::DELETE, &at(""), None).await.0, 204);
    assert_eq!(send(&app, &anna, M::GET, &at(""), None).await.0, 404);
    app.stop().await;
}

#[tokio::test]
async fn a_listener_creates_no_playlist() {
    let app = TestApp::start().await;
    let (_, client) = app.user("leo", "listener").await;
    let body = json!({ "name": "Mine" });
    let answer = send(&app, &client, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(code(&answer), (403, "listener_readonly"));
    let (status, list) = send(&app, &client, M::GET, "/api/playlists", None).await;
    assert_eq!((status, list), (200, json!([])));
    app.stop().await;
}

#[tokio::test]
async fn a_shared_playlist_is_read_only_for_the_others_who_save_a_copy() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    let (_, marco) = app.user("marco", "user").await;
    let (_, leo) = app.user("leo", "listener").await;
    let body = json!({ "name": "Road trip" });
    let (_, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    let id = page["id"].as_i64().unwrap();
    let at = |rest: &str| format!("/api/playlists/{id}{rest}");
    let tracks_body = Some(json!({ "tracks": [3, 1] }));
    assert_eq!(
        send(&app, &anna, M::POST, &at("/tracks"), tracks_body)
            .await
            .0,
        204
    );
    assert_eq!(
        send(&app, &marco, M::GET, &at(""), None).await.0,
        404,
        "not shared yet"
    );
    let share = Some(json!({ "shared": true }));
    assert_eq!(send(&app, &anna, M::PATCH, &at(""), share).await.0, 204);
    for client in [&marco, &leo] {
        let (status, page) = send(&app, client, M::GET, &at(""), None).await;
        assert_eq!(
            (status, &page["mine"], &page["owner"]),
            (200, &json!(false), &json!("anna"))
        );
        assert_eq!(tracks(&page), [3, 1]);
        let (_, list) = send(&app, client, M::GET, "/api/playlists", None).await;
        assert_eq!(list[0]["id"], id);
        let (_, found) = send(
            &app,
            client,
            M::GET,
            "/api/search?q=road&types=playlist",
            None,
        )
        .await;
        assert_eq!(
            found["playlists"],
            json!([{ "id": id, "name": "Road trip", "cover_hash": null }])
        );
    }
    let changes = [
        (M::PATCH, at(""), Some(json!({ "name": "Mine" }))),
        (M::POST, at("/tracks"), Some(json!({ "tracks": [2] }))),
        (M::POST, at("/move"), Some(json!({ "from": 0, "to": 1 }))),
        (M::DELETE, at("/tracks/0"), None),
        (M::DELETE, at(""), None),
    ];
    for (method, path, body) in changes {
        let answer = send(&app, &marco, method.clone(), &path, body.clone()).await;
        assert_eq!(code(&answer), (403, "not_owner"), "{method} {path}");
        let answer = send(&app, &leo, method.clone(), &path, body).await;
        assert_eq!(code(&answer), (403, "listener_readonly"), "{method} {path}");
    }
    let answer = send(&app, &leo, M::POST, &at("/copy"), None).await;
    assert_eq!(code(&answer), (403, "listener_readonly"));
    let (status, copy) = send(&app, &marco, M::POST, &at("/copy"), None).await;
    assert_eq!(status, 201);
    assert_eq!(
        (&copy["mine"], &copy["shared"], &copy["owner"]),
        (&json!(true), &json!(false), &json!("marco"))
    );
    assert_eq!(tracks(&copy), [3, 1]);
    let mine = format!("/api/playlists/{}/tracks", copy["id"]);
    let more = Some(json!({ "tracks": [2] }));
    assert_eq!(send(&app, &marco, M::POST, &mine, more).await.0, 204);
    let (_, page) = send(&app, &anna, M::GET, &at(""), None).await;
    assert_eq!(tracks(&page), [3, 1], "the original stays");
    app.stop().await;
}

#[tokio::test]
async fn sharing_needs_the_permission() {
    let app = TestApp::start().await;
    let (id, anna) = app.user("anna", "user").await;
    let body = json!({ "name": "Mine" });
    let (_, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    let path = format!("/api/playlists/{}", page["id"]);
    sqlx::query(r#"UPDATE users SET perm_overrides = '{"share_playlists": false}' WHERE id = ?"#)
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    for shared in [true, false] {
        let body = Some(json!({ "shared": shared }));
        let answer = send(&app, &anna, M::PATCH, &path, body).await;
        assert_eq!(code(&answer), (403, "forbidden_permission"));
    }
    let rename = Some(json!({ "name": "Still mine" }));
    assert_eq!(send(&app, &anna, M::PATCH, &path, rename).await.0, 204);
    app.stop().await;
}

#[tokio::test]
async fn a_change_tells_the_owner_and_everyone_once_shared() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna_id, anna) = app.user("anna", "user").await;
    let mut events = app.events.subscribe();
    let body = json!({ "name": "Mix" });
    let (_, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    let id = page["id"].as_i64().unwrap();
    let at = |rest: &str| format!("/api/playlists/{id}{rest}");
    let steps = [
        (
            M::POST,
            at("/tracks"),
            Some(json!({ "tracks": [1, 2] })),
            Audience::User(anna_id),
        ),
        (
            M::PATCH,
            at(""),
            Some(json!({ "shared": true })),
            Audience::All,
        ),
        (
            M::POST,
            at("/move"),
            Some(json!({ "from": 1, "to": 0 })),
            Audience::All,
        ),
        (
            M::PATCH,
            at(""),
            Some(json!({ "shared": false })),
            Audience::All,
        ),
        (M::DELETE, at("/tracks/1"), None, Audience::User(anna_id)),
        (M::DELETE, at(""), None, Audience::User(anna_id)),
    ];
    let event = events.try_recv().unwrap();
    assert_eq!(
        (event.name, event.audience),
        ("playlist.changed", Audience::User(anna_id))
    );
    for (method, path, body, audience) in steps {
        assert_eq!(
            send(&app, &anna, method, &path, body).await.0,
            204,
            "{path}"
        );
        let event = events.try_recv().unwrap();
        assert_eq!(
            (event.name, event.audience),
            ("playlist.changed", audience),
            "{path}"
        );
        assert_eq!(
            serde_json::from_str::<Value>(&event.data).unwrap(),
            json!({ "id": id })
        );
    }
    app.stop().await;
}

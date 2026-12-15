//! `POST /api/plays`: who may record a play, what the server refuses, and the plays and
//! stats it keeps.

mod common;

use common::library::load;
use common::{TestApp, now};
use serde_json::{Value, json};

/// Posts `body` to `/api/plays` from `client`: the status and the error code, if any.
async fn post(app: &TestApp, client: &reqwest::Client, body: Value) -> (u16, Option<String>) {
    let response = client
        .post(app.url("/api/plays"))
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

/// The plays of `user` for `track` in `plays` and in `play_stats`.
async fn counts(app: &TestApp, user: i64, track: i64) -> (i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM plays WHERE user_id = ?1 AND track_id = ?2),
                coalesce((SELECT play_count FROM play_stats WHERE user_id = ?1 AND track_id = ?2), 0)",
    )
    .bind(user)
    .bind(track)
    .fetch_one(app.db.read())
    .await
    .unwrap()
}

#[tokio::test]
async fn every_role_records_its_plays_once_each() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let at = now() - 600;
    for role in ["admin", "user", "listener"] {
        let (id, client) = app.user(role, role).await;
        for played_at in [at, at + 300, at + 300] {
            let play = json!({ "track_id": 1, "played_at": played_at, "listened_ms": 270_000 });
            assert_eq!(post(&app, &client, play).await, (204, None), "{role}");
        }
        assert_eq!(
            counts(&app, id, 1).await,
            (2, 2),
            "{role}: the repeated play counts once"
        );
        let tracks: Value = client
            .get(app.url("/api/tracks?sort=plays"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let so_what = &tracks["items"][0];
        assert_eq!(
            (so_what["id"].as_i64(), so_what["plays"].as_i64()),
            (Some(1), Some(2))
        );
        assert_eq!(so_what["last_played_at"].as_i64(), Some(at + 300));
    }
    app.stop().await;
}

#[tokio::test]
async fn an_invalid_play_is_refused() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (id, client) = app.user("anna", "user").await;
    let at = now();
    let cases = [
        // In the future.
        (
            json!({ "track_id": 1, "played_at": at + 3600, "listened_ms": 1000 }),
            422,
            "invalid_request",
        ),
        // Longer than "So What" (9 minutes) and the margin.
        (
            json!({ "track_id": 1, "played_at": at, "listened_ms": 600_000 }),
            422,
            "invalid_request",
        ),
        (
            json!({ "track_id": 1, "played_at": at, "listened_ms": -1 }),
            422,
            "invalid_request",
        ),
        // Unknown, then missing.
        (
            json!({ "track_id": 99, "played_at": at, "listened_ms": 1000 }),
            404,
            "not_found",
        ),
        (
            json!({ "track_id": 4, "played_at": at, "listened_ms": 1000 }),
            404,
            "not_found",
        ),
    ];
    for (body, status, code) in cases {
        let refused = post(&app, &client, body.clone()).await;
        assert_eq!(refused, (status, Some(code.to_owned())), "{body}");
    }
    let (status, _) = post(&app, &client, json!({ "track_id": 1 })).await;
    assert_eq!(status, 422, "fields are required");
    assert_eq!(counts(&app, id, 1).await, (0, 0));
    app.stop().await;
}

#[tokio::test]
async fn a_play_needs_a_signed_in_user() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let play = json!({ "track_id": 1, "played_at": now(), "listened_ms": 1000 });
    assert_eq!(
        post(&app, &app.client, play).await,
        (401, Some("unauthorized".to_owned()))
    );
    app.stop().await;
}

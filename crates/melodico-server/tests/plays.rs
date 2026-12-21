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

async fn clear(app: &TestApp, client: &reqwest::Client) -> u16 {
    client
        .delete(app.url("/api/me/plays"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

#[tokio::test]
async fn clearing_history_removes_only_my_music_plays_and_totals() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "user").await;
    let (other, _) = app.user("other", "user").await;
    common::library::play(&app.db, other, 1, now()).await;
    common::library::play(&app.db, anna, 1, now()).await;
    common::library::rate(&app.db, anna, "track", 1, 4).await;
    common::library::favor(&app.db, anna, "track", 1).await;
    sqlx::query("INSERT INTO playlists (owner_id, name) VALUES (?, 'Drive')")
        .bind(anna)
        .execute(app.db.write())
        .await
        .unwrap();
    // Even after losing access to music, the user can clear past plays.
    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(anna)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(clear(&app, &app.client).await, 401);
    assert_eq!(counts(&app, anna, 1).await, (1, 1));
    assert_eq!(clear(&app, &client).await, 204);
    assert_eq!(counts(&app, anna, 1).await, (0, 0));
    assert_eq!(counts(&app, other, 1).await, (1, 1));
    let kept: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM ratings WHERE user_id = ?1),
                (SELECT count(*) FROM favorites WHERE user_id = ?1),
                (SELECT count(*) FROM playlists WHERE owner_id = ?1)",
    )
    .bind(anna)
    .fetch_one(app.db.read())
    .await
    .unwrap();
    assert_eq!(kept, (1, 1, 1));
    app.stop().await;
}

#[tokio::test]
async fn clearing_a_large_history_finishes_within_the_request_timeout() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (user, client) = app.user("anna", "listener").await;
    sqlx::query(
        "WITH RECURSIVE times(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM times WHERE n < 100000)
         INSERT INTO plays (user_id, track_id, played_at, source)
         SELECT ?, 1, n, 'subsonic' FROM times",
    )
    .bind(user)
    .execute(app.db.write())
    .await
    .unwrap();
    assert_eq!(counts(&app, user, 1).await, (100_000, 100_000));
    assert_eq!(clear(&app, &client).await, 204);
    assert_eq!(counts(&app, user, 1).await, (0, 0));
    app.stop().await;
}

//! `GET /api/me/home`: the Home of each user, in the user's time zone, and the parts that
//! follow the libraries of the user.

mod common;

use common::library::{load, play};
use common::{TestApp, now};
use serde_json::Value;

async fn get(client: &reqwest::Client, app: &TestApp, path: &str) -> (u16, Value) {
    let response = client.get(app.url(path)).send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap())
}

#[tokio::test]
async fn each_user_gets_a_home_of_their_own() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "listener").await;
    let (_, other) = app.user("bruno", "user").await;
    play(&app.db, anna, 1, now() - 60).await;
    // "Riprendi" goes by the saved queue: the whole of "Kind of Blue", at its start.
    sqlx::query(
        "INSERT INTO play_queue (user_id, track_ids, current_index, position_ms, updated_at, changed_by)
         SELECT ?, json_group_array(id), 0, 0, 0, 'Melodico web'
         FROM (SELECT id FROM tracks WHERE album_id = 1 ORDER BY id)",
    )
    .bind(anna)
    .execute(app.db.write())
    .await
    .unwrap();
    let (status, home) = get(&client, &app, "/api/me/home?tz=Europe/Rome").await;
    assert_eq!(status, 200, "{home}");
    assert_eq!(home["week"]["listened_ms"], 60_000);
    assert_eq!(home["week"]["days_ms"].as_array().unwrap().len(), 7);
    assert_eq!(home["album_of_month"]["title"], "Kind of Blue");
    assert_eq!(home["artist_of_month"]["name"], "Miles Davis");
    assert_eq!(
        (&home["resume"]["track_id"], &home["resume"]["percent"]),
        (&Value::from(1), &Value::from(0))
    );
    let added: Vec<i64> = home["recently_added"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["id"].as_i64())
        .collect();
    assert_eq!(added, [2, 1], "the latest first; no album without tracks");
    let heat = home["rhythm"]["heatmap"].as_array().unwrap();
    assert_eq!(heat.len(), 7);
    let plays: i64 = heat
        .iter()
        .flat_map(|day| day.as_array().unwrap())
        .filter_map(Value::as_i64)
        .sum();
    assert_eq!(plays, 1);
    let (_, theirs) = get(&other, &app, "/api/me/home?tz=UTC").await;
    assert_eq!(theirs["week"]["listened_ms"], 0);
    assert_eq!(theirs["resume"], Value::Null);
    assert_eq!(theirs["rhythm"]["peak"], Value::Null);
    app.stop().await;
}

#[tokio::test]
async fn an_unknown_time_zone_is_refused() {
    let app = TestApp::start().await;
    let (_, client) = app.user("anna", "user").await;
    let (status, body) = get(&client, &app, "/api/me/home?tz=Mars/Olympus").await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (422, Some("invalid_request"))
    );
    let (status, _) = get(&client, &app, "/api/me/home").await;
    assert_eq!(status, 400, "tz is required");
    app.stop().await;
}

#[tokio::test]
async fn the_home_shows_only_the_libraries_of_the_user() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "user").await;
    play(&app.db, anna, 1, now() - 60).await;
    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(anna)
        .execute(app.db.write())
        .await
        .unwrap();
    let (status, home) = get(&client, &app, "/api/me/home?tz=UTC").await;
    assert_eq!(status, 200);
    assert_eq!(home["week"]["listened_ms"], 0);
    assert_eq!(home["recently_added"], Value::Array(vec![]));
    assert_eq!(home["album_of_month"], Value::Null);
    app.stop().await;
}

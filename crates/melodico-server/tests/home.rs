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

/// A time zone where the hour before now and the hour after it are in the same day: a play of a minute ago
/// counts in this week and in this month whenever the test runs, the first minute of a Monday included.
fn zone() -> &'static str {
    if (3600..82_800).contains(&now().rem_euclid(86_400)) {
        "UTC"
    } else {
        "Asia/Tokyo"
    }
}

#[tokio::test]
async fn each_user_gets_a_home_of_their_own() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "listener").await;
    let (_, other) = app.user("bruno", "user").await;
    play(&app.db, anna, 1, now() - 60).await;
    sqlx::query("UPDATE albums SET added_at = ? + id")
        .bind(now() - 10)
        .execute(app.db.write())
        .await
        .unwrap();
    let (status, home) = get(&client, &app, &format!("/api/me/home?tz={}", zone())).await;
    assert_eq!(status, 200, "{home}");
    assert_eq!(home["week"]["listened_ms"], 60_000);
    assert_eq!(home["week"]["days_ms"].as_array().unwrap().len(), 7);
    assert_eq!(home["album_of_month"]["title"], "Kind of Blue");
    assert_eq!(home["artist_of_month"]["name"], "Miles Davis");
    assert!(home.get("resume").is_none());
    assert_eq!(home["genres_of_month"]["plays"], 1);
    assert_eq!(home["genres_of_month"]["genres"][0]["name"], "Jazz");
    assert_eq!(home["library"]["albums"], 2);
    assert_eq!(home["library"]["tracks"], 3);
    assert_eq!(home["library"]["lossless_percent"], 67);
    assert_eq!(home["recently_added"][0]["genre"], "Soul");
    assert_eq!(home["recently_added"][0]["year"], 1965);
    assert_eq!(home["recently_added"][0]["format"], "MP3 320");
    let added: Vec<i64> = home["recently_added"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["id"].as_i64())
        .collect();
    assert_eq!(added, [2, 1], "the latest first; no album without tracks");
    let heat = home["rhythm"]["heatmap"].as_array().unwrap();
    assert_eq!(heat.len(), 7);
    let minutes: i64 = heat
        .iter()
        .flat_map(|day| day.as_array().unwrap())
        .filter_map(Value::as_i64)
        .sum();
    assert_eq!(minutes, 1);
    let (_, theirs) = get(&other, &app, "/api/me/home?tz=UTC").await;
    assert_eq!(theirs["week"]["listened_ms"], 0);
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

#[tokio::test]
async fn stopping_stats_freezes_only_the_rhythm_and_week() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "user").await;
    // Stop one minute ago, so no wall-clock wait is needed for the boundary play.
    let at = now() - 60;
    let path = format!("/api/me/home?tz={}", zone());
    let prefs = serde_json::json!({"listening_stats": false, "listening_stats_off_at": at});
    sqlx::query("UPDATE users SET prefs = ? WHERE id = ?")
        .bind(prefs.to_string())
        .bind(anna)
        .execute(app.db.write())
        .await
        .unwrap();
    play(&app.db, anna, 1, at - 1).await;
    let (_, before) = get(&client, &app, &path).await;
    assert_eq!(before["week"]["listened_ms"], 60_000);
    play(&app.db, anna, 1, at).await;
    let (_, frozen) = get(&client, &app, &path).await;
    assert_eq!(before["week"], frozen["week"]);
    assert_eq!(before["rhythm"], frozen["rhythm"]);
    assert_eq!(frozen["artist_of_month"]["plays"], 2);
    assert_eq!(frozen["genres_of_month"]["plays"], 2);

    client
        .put(app.url("/api/me/prefs"))
        .header("sec-fetch-site", "same-origin")
        .json(&serde_json::json!({"listening_stats": true}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let (_, after) = get(&client, &app, &path).await;
    assert_eq!(after["week"]["listened_ms"], 120_000);
    assert_ne!(before["rhythm"], after["rhythm"]);
    app.stop().await;
}

/// Compare a single user's Home with the playlist shelf enabled and disabled.
#[tokio::test]
#[ignore = "manual timing on an idle machine"]
async fn time_home_playlists() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "user").await;
    let (bruno, _) = app.user("bruno", "user").await;
    sqlx::query(
        "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<1000)
         INSERT INTO playlists(id, owner_id, name, shared, updated_at)
         SELECT i, CASE WHEN i%2=0 THEN ? ELSE ? END, 'test', 1, i/3 FROM n",
    )
    .bind(anna)
    .bind(bruno)
    .execute(app.db.write())
    .await
    .unwrap();
    sqlx::query(
        "WITH RECURSIVE n(i) AS (VALUES(0) UNION ALL SELECT i+1 FROM n WHERE i<99)
         INSERT INTO playlist_tracks(playlist_id, position, track_id)
         SELECT p.id, i, 1+i%3 FROM playlists AS p CROSS JOIN n",
    )
    .execute(app.db.write())
    .await
    .unwrap();

    let mut shelf = melodico_core::playlists::list(&app.db, anna).await.unwrap();
    assert_eq!(shelf.len(), 1000);
    shelf.retain(|p| p.mine);
    shelf.truncate(4);
    for music in [true, false] {
        sqlx::query("UPDATE users SET lib_music = ? WHERE id = ?")
            .bind(music)
            .bind(anna)
            .execute(app.db.write())
            .await
            .unwrap();
        if !music {
            shelf.clear();
        }
        let expected = serde_json::to_value(&shelf).unwrap();
        for run in 0..=9 {
            let start = std::time::Instant::now();
            let (status, home) = get(&client, &app, "/api/me/home?tz=UTC").await;
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(status, 200);
            assert_eq!(home["playlists"], expected);
            println!("music={music} run={run} {ms:.3} ms");
        }
    }
    app.stop().await;
}

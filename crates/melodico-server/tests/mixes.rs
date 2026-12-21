//! `GET /api/me/mixes` and `GET /api/mixes/{kind}`: the mixes of each user and the
//! artist radio, for the music library only.

mod common;

use std::collections::BTreeSet;

use common::library::{load, play, rate};
use common::{TestApp, now};
use serde_json::Value;

async fn get(client: &reqwest::Client, app: &TestApp, path: &str) -> (u16, Value) {
    let response = client.get(app.url(path)).send().await.unwrap();
    let status = response.status().as_u16();
    let text = response.text().await.unwrap();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn ids(items: &Value, key: &str) -> BTreeSet<i64> {
    items
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item[key].as_i64())
        .collect()
}

#[tokio::test]
async fn the_home_lists_the_mixes_and_each_plays_its_tracks() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "user").await;
    rate(&app.db, anna, "track", 1, 5).await;
    sqlx::query("UPDATE albums SET dominant_color = '#ffffff'")
        .execute(app.db.write())
        .await
        .unwrap();
    // A rating counts in the mixes from the day after.
    sqlx::query("UPDATE ratings SET updated_at = ?")
        .bind(now() - 2 * 86_400)
        .execute(app.db.write())
        .await
        .unwrap();
    play(&app.db, anna, 3, now() - 2 * 86_400).await;

    let (status, mixes) = get(&client, &app, "/api/me/mixes?tz=Europe/Rome").await;
    assert_eq!(status, 200, "{mixes}");
    assert_eq!(mixes[0]["covers"][0]["dominant_color"], "#ffffff");
    assert_eq!(mixes[0]["covers"][0]["ambient_color"], "#6b6b6b");
    let kinds: BTreeSet<&str> = mixes
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["kind"].as_str())
        .collect();
    assert_eq!(
        kinds,
        BTreeSet::from(["artist_radio", "five_stars", "unplayed"])
    );
    let radio = mixes
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["kind"] == "artist_radio")
        .unwrap();
    assert_eq!(
        radio["artist"]["name"], "Nina Simone",
        "played most this week"
    );

    let (status, stars) = get(&client, &app, "/api/mixes/five_stars?tz=UTC").await;
    assert_eq!(status, 200, "{stars}");
    assert_eq!(ids(&stars["tracks"], "id"), BTreeSet::from([1]));
    assert_eq!(stars["track_count"], 1);
    assert_eq!(stars["covers"][0]["album_id"], 1);
    assert_eq!(stars["covers"][0]["dominant_color"], "#ffffff");
    assert_eq!(stars["covers"][0]["ambient_color"], "#6b6b6b");
    let (_, unplayed) = get(&client, &app, "/api/mixes/unplayed?tz=UTC").await;
    assert_eq!(
        ids(&unplayed["tracks"], "id"),
        BTreeSet::from([1, 2]),
        "Kind of Blue"
    );
    let (status, seeded) = get(&client, &app, "/api/mixes/artist_radio?tz=UTC&seed=1").await;
    assert_eq!(status, 200, "{seeded}");
    assert_eq!(seeded["artist"]["name"], "Miles Davis");
    assert_eq!(
        ids(&seeded["tracks"], "id"),
        BTreeSet::from([1, 2, 3]),
        "Nina Simone shares Jazz; the missing track is left out"
    );

    for (path, expected) in [
        ("/api/mixes/artist_radio?tz=UTC&seed=99", 404),
        ("/api/mixes/five_stars?tz=UTC&seed=1", 422),
        ("/api/mixes/mood?tz=UTC", 400),
        ("/api/mixes/five_stars", 400),
        ("/api/me/mixes?tz=Mars/Olympus", 422),
    ] {
        assert_eq!(get(&client, &app, path).await.0, expected, "{path}");
    }
    app.stop().await;
}

#[tokio::test]
async fn the_mixes_need_the_music_library() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "listener").await;
    assert_eq!(get(&client, &app, "/api/me/mixes?tz=UTC").await.0, 200);
    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(anna)
        .execute(app.db.write())
        .await
        .unwrap();
    for path in ["/api/me/mixes?tz=UTC", "/api/mixes/unplayed?tz=UTC"] {
        assert_eq!(get(&client, &app, path).await.0, 403, "{path}");
    }
    app.stop().await;
}

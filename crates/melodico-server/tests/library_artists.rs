//! The artists, tracks and genres of the library API.

mod common;

use common::TestApp;
use common::library::{favor, load, play, rate};
use serde_json::Value;

async fn get(client: &reqwest::Client, app: &TestApp, path: &str) -> (u16, Value) {
    let response = client.get(app.url(path)).send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap())
}

fn ids(page: &Value) -> Vec<i64> {
    let items = page["items"].as_array().unwrap();
    items.iter().map(|a| a["id"].as_i64().unwrap()).collect()
}

#[tokio::test]
async fn a_guest_is_not_listed_but_has_a_page_with_its_collaborations() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "listener").await;
    play(&app.db, anna, 3, 1000).await;
    let (status, page) = get(&client, &app, "/api/artists").await;
    assert_eq!(status, 200);
    assert_eq!(ids(&page), [1, 2], "John Coltrane is only a guest");
    assert_eq!(page["total"], 2);
    assert_eq!(page["items"][0]["genre"], "Jazz");
    let (_, page) = get(&client, &app, "/api/artists?sort=plays").await;
    assert_eq!(ids(&page), [2, 1]);
    let (_, page) = get(&client, &app, "/api/artists?genre=2").await;
    assert_eq!(ids(&page), [2]);

    let (status, guest) = get(&client, &app, "/api/artists/3").await;
    assert_eq!(status, 200);
    assert_eq!(guest["artist"]["name"], "John Coltrane");
    assert_eq!(guest["featured_count"], 1);
    assert_eq!(guest["radio"], false, "no track of its own to start from");
    assert_eq!(guest["albums"], Value::Array(vec![]));
    let collaborations = guest["collaborations"].as_array().unwrap();
    assert_eq!(collaborations.len(), 1);
    assert_eq!(collaborations[0]["title"], "So What");
    assert_eq!(collaborations[0]["album"], "Kind of Blue");

    let (_, miles) = get(&client, &app, "/api/artists/1").await;
    assert_eq!(miles["albums"][0]["title"], "Kind of Blue");
    assert_eq!(miles["radio"], true);
    assert_eq!(
        (&miles["similar"], &miles["similar_count"]),
        (&Value::Array(vec![]), &Value::from(0)),
        "Nina Simone is Soul, with Jazz only on a track"
    );
    let (status, body) = get(&client, &app, "/api/artists/99").await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (404, &Value::from("not_found"))
    );
    app.stop().await;
}

#[tokio::test]
async fn the_artist_page_shows_the_most_played_tracks() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "user").await;
    for at in [10, 20] {
        play(&app.db, anna, 2, at).await;
    }
    play(&app.db, anna, 1, 30).await;
    let (_, miles) = get(&client, &app, "/api/artists/1").await;
    let top: Vec<_> = miles["top_tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].clone())
        .collect();
    assert_eq!(top, [Value::from(2), Value::from(1)]);
    assert_eq!(
        (
            miles["artist"]["plays"].as_i64(),
            miles["artist"]["last_played_at"].as_i64()
        ),
        (Some(3), Some(30))
    );
    app.stop().await;
}

#[tokio::test]
async fn the_tracks_sort_on_every_column_and_filter() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "user").await;
    rate(&app.db, anna, "track", 3, 4).await;
    favor(&app.db, anna, "track", 1).await;
    play(&app.db, anna, 2, 50).await;
    for (query, expected) in [
        ("", vec![1, 2, 3]),
        ("sort=title", vec![2, 3, 1]),
        ("sort=artist&order=desc", vec![3, 2, 1]),
        ("sort=album", vec![1, 2, 3]),
        ("sort=genre", vec![1, 2, 3]),
        ("sort=year", vec![3, 2, 1]),
        ("sort=added", vec![3, 2, 1]),
        ("sort=duration", vec![3, 1, 2]),
        ("sort=rating", vec![3, 2, 1]),
        ("sort=plays", vec![2, 3, 1]),
        ("sort=last", vec![2, 3, 1]),
        ("sort=quality", vec![1, 2, 3]),
        ("genre=1", vec![1, 2, 3]),
        ("genre=2", vec![3]),
        ("year_to=1960", vec![1, 2]),
        ("min_rating=4", vec![3]),
        ("favorites=true", vec![1]),
        ("unplayed=true", vec![1, 3]),
        ("quality=hires", vec![1, 2]),
        ("quality=lossy", vec![3]),
    ] {
        let (status, page) = get(&client, &app, &format!("/api/tracks?{query}")).await;
        assert_eq!((status, ids(&page)), (200, expected.clone()), "{query}");
        assert_eq!(page["total"], expected.len(), "{query}");
    }
    let (_, first) = get(&client, &app, "/api/tracks?sort=duration&limit=2").await;
    let cursor = first["next"].as_str().unwrap();
    let (_, rest) = get(
        &client,
        &app,
        &format!("/api/tracks?sort=duration&limit=2&cursor={cursor}"),
    )
    .await;
    assert_eq!(
        (ids(&rest), &rest["next"], &rest["total"]),
        (vec![2], &Value::Null, &Value::from(3))
    );
    let track = &first["items"][0];
    assert_eq!(track["artists"][0]["name"], "Nina Simone");
    assert_eq!(track["genres"][0]["name"], "Soul");
    let (status, _) = get(&client, &app, "/api/tracks?quality=vinyl").await;
    assert_eq!(status, 400);
    app.stop().await;
}

#[tokio::test]
async fn a_draw_gives_one_page_of_the_filtered_tracks_that_play() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "listener").await;
    play(&app.db, anna, 2, 50).await;
    sqlx::query("INSERT INTO disabled_tracks (user_id, track_id) VALUES (?, 3)")
        .bind(anna)
        .execute(app.db.write())
        .await
        .unwrap();
    for (query, expected) in [
        ("", vec![1, 2]),
        ("&sort=title", vec![2, 1]),
        ("&unplayed=true", vec![1]),
        ("&disabled=true", vec![]),
    ] {
        let (status, page) = get(&client, &app, &format!("/api/tracks?random=true{query}")).await;
        assert_eq!((status, ids(&page)), (200, expected.clone()), "{query}");
        assert_eq!(page["total"], expected.len(), "{query}");
    }
    let mut seen = Vec::new();
    // One draw in 2 gives each track: 40 draws miss one less than once in a hundred billion runs.
    for _ in 0..40 {
        let (_, page) = get(&client, &app, "/api/tracks?random=true&limit=1").await;
        assert_eq!(
            (&page["next"], &page["total"]),
            (&Value::Null, &Value::from(1))
        );
        seen.extend(ids(&page));
    }
    assert_eq!(seen.len(), 40, "one track each");
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, [1, 2]);
    app.stop().await;
}

#[tokio::test]
async fn the_genres_count_albums_artists_and_tracks() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, client) = app.user("anna", "user").await;
    let (status, genres) = get(&client, &app, "/api/genres").await;
    assert_eq!(status, 200);
    assert_eq!(
        genres,
        serde_json::json!([
            {"id": 1, "name": "Jazz", "album_count": 2, "artist_count": 2, "track_count": 3},
            {"id": 2, "name": "Soul", "album_count": 1, "artist_count": 1, "track_count": 1}
        ])
    );
    app.stop().await;
}

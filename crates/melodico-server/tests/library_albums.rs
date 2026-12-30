//! The albums of the library API: the grid, the page of an album and the summary.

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
async fn the_grid_shows_the_albums_with_the_data_of_each_user() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "user").await;
    let (bruno, other) = app.user("bruno", "listener").await;
    rate(&app.db, anna, "track", 1, 5).await;
    rate(&app.db, anna, "track", 2, 4).await;
    rate(&app.db, bruno, "track", 3, 2).await;
    play(&app.db, anna, 1, 1000).await;
    play(&app.db, anna, 2, 2000).await;
    let (status, page) = get(&client, &app, "/api/albums").await;
    assert_eq!(status, 200);
    assert_eq!(
        ids(&page),
        [2, 1],
        "the latest first; no album without tracks"
    );
    assert_eq!(page["total"], 2);
    assert_eq!(page["next"], Value::Null);
    let blue = &page["items"][1];
    assert_eq!(blue["title"], "Kind of Blue");
    assert_eq!(blue["artist"], "Miles Davis");
    assert_eq!(blue["format"], "FLAC 24/96");
    assert_eq!(
        (blue["plays"].as_i64(), blue["track_rating"].as_f64()),
        (Some(2), Some(4.5))
    );
    let (_, page) = get(&other, &app, "/api/albums?sort=rating").await;
    assert_eq!(ids(&page), [2, 1]);
    assert_eq!(page["items"][1]["plays"], 0);
    assert_eq!(page["items"][1]["track_rating"], Value::Null);
    app.stop().await;
}

#[tokio::test]
async fn the_grid_filters_sorts_and_pages() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "user").await;
    favor(&app.db, anna, "album", 2).await;
    rate(&app.db, anna, "track", 3, 4).await;
    for (query, expected) in [
        ("sort=title", vec![1, 2]),
        ("sort=title&order=desc", vec![2, 1]),
        ("sort=year", vec![2, 1]),
        ("sort=artist", vec![1, 2]),
        ("genre=1", vec![2, 1]),
        ("genre=2", vec![2]),
        ("artist=1", vec![1]),
        ("year_from=1960", vec![2]),
        ("year_to=1960", vec![1]),
        ("favorites=true", vec![2]),
        ("genre=1&sort=title&favorites_first=true", vec![2, 1]),
        ("min_rating=4", vec![2]),
    ] {
        let (status, page) = get(&client, &app, &format!("/api/albums?{query}")).await;
        assert_eq!((status, ids(&page)), (200, expected), "{query}");
    }
    let (_, first) = get(&client, &app, "/api/albums?sort=title&limit=1").await;
    assert_eq!((ids(&first), &first["total"]), (vec![1], &Value::from(2)));
    let cursor = first["next"].as_str().unwrap();
    let path = format!("/api/albums?sort=title&limit=1&cursor={cursor}");
    let (_, second) = get(&client, &app, &path).await;
    assert_eq!((ids(&second), &second["next"]), (vec![2], &Value::Null));
    let path = format!("/api/albums?sort=year&cursor={cursor}");
    for path in [
        path.as_str(),
        "/api/albums?cursor=nonsense",
        "/api/albums?min_rating=6",
    ] {
        let (status, body) = get(&client, &app, path).await;
        assert_eq!(
            (status, &body["error"]["code"]),
            (422, &Value::from("invalid_request")),
            "{path}"
        );
    }
    let (status, _) = get(&client, &app, "/api/albums?sort=color").await;
    assert_eq!(status, 400);
    app.stop().await;
}

#[tokio::test]
async fn the_album_page_shows_its_tracks_with_guests_and_user_data() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna, client) = app.user("anna", "user").await;
    rate(&app.db, anna, "track", 1, 5).await;
    rate(&app.db, anna, "album", 1, 3).await;
    favor(&app.db, anna, "track", 2).await;
    play(&app.db, anna, 1, 1000).await;
    play(&app.db, anna, 1, 3000).await;
    let (status, album) = get(&client, &app, "/api/albums/1").await;
    assert_eq!(status, 200);
    assert_eq!(album["folder"], "Miles Davis/Kind of Blue");
    assert_eq!(
        (album["rating"].as_i64(), album["favorite"].as_bool()),
        (Some(3), Some(false))
    );
    assert_eq!(
        (
            album["rated_count"].as_i64(),
            album["track_rating"].as_f64()
        ),
        (Some(1), Some(5.0))
    );
    assert_eq!(
        (album["plays"].as_i64(), album["last_played_at"].as_i64()),
        (Some(2), Some(3000))
    );
    assert_eq!(album["genres"][0]["name"], "Jazz");
    let tracks = album["discs"][0]["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 2);
    let so_what = &tracks[0];
    assert_eq!(so_what["title"], "So What");
    assert_eq!(so_what["artists"][0]["name"], "Miles Davis");
    assert_eq!(so_what["guests"][0]["name"], "John Coltrane");
    assert_eq!(so_what["quality"]["hires"], true);
    assert_eq!(
        (so_what["rating"].as_i64(), so_what["plays"].as_i64()),
        (Some(5), Some(2))
    );
    assert_eq!(tracks[1]["favorite"], true);
    for path in ["/api/albums/3", "/api/albums/99"] {
        let (status, body) = get(&client, &app, path).await;
        assert_eq!(
            (status, &body["error"]["code"]),
            (404, &Value::from("not_found")),
            "{path}"
        );
    }
    app.stop().await;
}

#[tokio::test]
async fn the_summary_counts_the_library() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, client) = app.user("anna", "listener").await;
    let (status, summary) = get(&client, &app, "/api/library/summary").await;
    assert_eq!(status, 200);
    assert_eq!(
        summary,
        serde_json::json!({"albums": 2, "artists": 2, "tracks": 3, "duration_ms": 1_500_000})
    );
    app.stop().await;
}

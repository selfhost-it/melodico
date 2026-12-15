//! `GET /api/search`: results by kind, the user's plays, libraries and parameters.

mod common;

use common::TestApp;
use serde_json::{Value, json};

/// An album "Uno" of the artist "Beyoncé" with two tracks titled "Uno" (1 and 2).
const LIBRARY: &str = "
INSERT INTO folders (id, path, parent_id, name, mtime) VALUES (1, 'B', NULL, 'B', 0), (2, 'B/U', 1, 'U', 0);
INSERT INTO artists (id, name, sort_name, name_norm, album_count, track_count)
    VALUES (1, 'Beyoncé', 'beyoncé', 'beyoncé', 1, 2);
INSERT INTO albums (id, folder_id, title, sort_title, album_artist_id, track_count, year)
    VALUES (1, 2, 'Uno', 'uno', 1, 2, 2016);
INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint, title, sort_title,
                    codec, container, is_lossless, is_hires, duration_ms) VALUES
    (1, 1, 2, 'B/U/1.flac', 1, 0, 'f1', 'Uno', 'uno', 'flac', 'flac', 1, 0, 1000),
    (2, 1, 2, 'B/U/2.flac', 1, 0, 'f2', 'Uno', 'uno', 'flac', 'flac', 1, 0, 2000);
INSERT INTO track_artists (track_id, artist_id, role, position) VALUES (1, 1, 'primary', 0), (2, 1, 'primary', 0);
";

async fn library(app: &TestApp) {
    sqlx::raw_sql(LIBRARY)
        .execute(app.db.write())
        .await
        .unwrap();
    let mut tx = app.db.begin_write().await.unwrap();
    melodico_core::search::sync(&mut tx).await.unwrap();
    tx.commit().await.unwrap();
}

async fn search(app: &TestApp, client: &reqwest::Client, query: &str) -> (u16, Value) {
    let response = client
        .get(app.url(&format!("/api/search?{query}")))
        .send()
        .await
        .unwrap();
    (response.status().as_u16(), response.json().await.unwrap())
}

fn ids(found: &Value, kind: &str) -> Vec<i64> {
    found[kind]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn the_results_come_by_kind_with_the_users_plays_first() {
    let app = TestApp::start().await;
    library(&app).await;
    let (anna, anna_client) = app.user("anna", "user").await;
    let (bruno, bruno_client) = app.user("bruno", "listener").await;
    sqlx::query("INSERT INTO plays (user_id, track_id, played_at, source) VALUES (?, 2, 1, 'web'), (?, 1, 1, 'web')")
        .bind(anna)
        .bind(bruno)
        .execute(app.db.write())
        .await
        .unwrap();
    let (status, found) = search(&app, &anna_client, "q=uno").await;
    assert_eq!(status, 200);
    assert_eq!(
        found,
        json!({
            "albums": [{"id": 1, "title": "Uno", "artist_id": 1, "artist": "Beyoncé", "year": 2016, "cover_hash": null}],
            "artists": [],
            "tracks": [
                {"id": 2, "title": "Uno", "artist": "Beyoncé", "album_id": 1, "album": "Uno", "duration_ms": 2000, "cover_hash": null},
                {"id": 1, "title": "Uno", "artist": "Beyoncé", "album_id": 1, "album": "Uno", "duration_ms": 1000, "cover_hash": null}
            ],
            "playlists": []
        })
    );
    let (_, found) = search(&app, &bruno_client, "q=UNO&types=track").await;
    assert_eq!(ids(&found, "tracks"), [1, 2]);
    assert_eq!(ids(&found, "albums"), Vec::<i64>::new());
    let (_, found) = search(
        &app,
        &bruno_client,
        "q=beyonce&types=artist,album,artist&limit=1",
    )
    .await;
    assert_eq!(ids(&found, "artists"), [1]);
    let (_, found) = search(&app, &bruno_client, "q=b").await;
    assert_eq!(ids(&found, "artists"), [1], "one character finds a prefix");
    let (_, found) = search(&app, &bruno_client, "q=").await;
    assert_eq!(
        found,
        json!({"albums": [], "artists": [], "tracks": [], "playlists": []})
    );
    app.stop().await;
}

#[tokio::test]
async fn search_needs_a_user_and_the_music_library() {
    let app = TestApp::start().await;
    library(&app).await;
    let anonymous = app
        .client
        .get(app.url("/api/search?q=uno"))
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 401);
    let (id, client) = app.user("anna", "user").await;
    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let (status, found) = search(&app, &client, "q=uno").await;
    assert_eq!(status, 200);
    assert_eq!(
        found,
        json!({"albums": [], "artists": [], "tracks": [], "playlists": []})
    );
    app.stop().await;
}

#[tokio::test]
async fn unknown_types_and_limits_out_of_range_are_refused() {
    let app = TestApp::start().await;
    let (_, client) = app.user("anna", "user").await;
    for query in [
        "q=a&types=genre",
        "q=a&types=",
        "q=a&limit=0",
        "q=a&limit=51",
    ] {
        let (status, body) = search(&app, &client, query).await;
        assert_eq!(
            (status, &body["error"]["code"]),
            (422, &json!("invalid_request")),
            "{query}"
        );
    }
    let (status, _) = search(&app, &client, "q=a&limit=many").await;
    assert_eq!(status, 400);
    app.stop().await;
}

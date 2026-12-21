//! Playlist starts belong to the listener, even for read-only access to a shared playlist.

mod common;

use common::TestApp;
use melodico_core::playlists::{self, Edit};
use reqwest::{Client, Response, StatusCode};
use serde_json::Value;

async fn play(app: &TestApp, client: &Client, id: i64) -> Response {
    client
        .post(app.url(&format!("/api/playlists/{id}/played")))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap()
}

async fn list(app: &TestApp, client: &Client) -> Vec<Value> {
    client
        .get(app.url("/api/playlists"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn only_signed_in_listeners_who_can_see_a_playlist_can_record_a_start() {
    let app = TestApp::start().await;
    let (owner, anna) = app.user("anna", "user").await;
    let (_, bruno) = app.user("bruno", "listener").await;
    let id = playlists::create(&app.db, owner, "Mix", "").await.unwrap();
    assert_eq!(
        play(&app, &Client::new(), id).await.status(),
        StatusCode::UNAUTHORIZED
    );
    for hidden in [id, 999] {
        let response = play(&app, &bruno, hidden).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            response.json::<Value>().await.unwrap()["error"]["code"],
            "not_found"
        );
    }

    playlists::update(
        &app.db,
        owner,
        id,
        &Edit {
            shared: Some(true),
            ..Edit::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        play(&app, &bruno, id).await.status(),
        StatusCode::NO_CONTENT
    );
    let visible = list(&app, &bruno).await;
    assert_eq!(visible[0]["id"], id);
    assert!(visible[0]["played_at"].as_i64().unwrap() > 0);
    assert_eq!(
        list(&app, &anna).await[0].get("played_at"),
        Some(&Value::Null)
    );
    assert_eq!(play(&app, &anna, id).await.status(), StatusCode::NO_CONTENT);
    app.stop().await;
}

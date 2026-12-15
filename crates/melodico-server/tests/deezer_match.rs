//! Step 3 of the import, against a fake Deezer (wiremock): the files of an album matched
//! with the tracks of a Deezer album, and the errors.

mod common;

use common::TestApp;
use common::library::load;
use serde_json::{Value, json};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Deezer with album 2 and its three tracks, each asked for once.
async fn deezer() -> MockServer {
    let server = MockServer::start().await;
    let album = json!({
        "id": 2, "title": "Kind of Blue", "release_date": "1959-08-17", "label": "Columbia",
        "record_type": "album", "artist": {"id": 3, "name": "Miles Davis"},
        "genres": {"data": []}, "nb_tracks": 3
    });
    let data: Vec<Value> = [
        ("Blue in Green", 361),
        ("So What", 545),
        ("Flamenco Sketches", 560),
    ]
    .iter()
    .zip(10..)
    .map(|((title, duration), id)| {
        json!({"id": id, "title": title, "duration": duration, "track_position": id - 9,
                   "disk_number": 1, "isrc": null, "artist": {"id": 3, "name": "Miles Davis"}})
    })
    .collect();
    let answers = [
        ("/album/2", json!(album)),
        ("/album/2/tracks", json!({"data": data, "total": 3})),
    ];
    for (p, body) in answers {
        Mock::given(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .expect(1)
            .mount(&server)
            .await;
    }
    server
}

async fn matching(
    app: &TestApp,
    client: &reqwest::Client,
    album: i64,
    body: Value,
) -> (u16, Value) {
    let response = client
        .post(app.url(&format!("/api/albums/{album}/deezer/match")))
        .header("sec-fetch-site", "same-origin")
        .json(&body)
        .send()
        .await
        .unwrap();
    (response.status().as_u16(), response.json().await.unwrap())
}

#[tokio::test]
async fn each_file_gets_a_track_of_deezer_once() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (_, admin) = app.user("anna", "admin").await;
    // "So What" has its title tag; "Blue in Green" has none, so its name decides.
    for _ in 0..2 {
        let (status, body) = matching(&app, &admin, 1, json!({"deezer_album_id": 2})).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            body["files"],
            json!([
                {"track_id": 1, "name": "01 So What.flac", "duration": 540,
                 "deezer_track_id": 11, "method": "same_title"},
                {"track_id": 2, "name": "02 Blue in Green.flac", "duration": 360,
                 "deezer_track_id": 10, "method": "file_name"},
            ])
        );
        assert_eq!(
            body["tracks"][2],
            json!({"id": 12, "title": "Flamenco Sketches", "duration": 560, "disc": 1, "position": 3})
        );
    }
}

#[tokio::test]
async fn an_album_missing_here_or_on_deezer_is_a_404_and_the_permission_is_needed() {
    let server = MockServer::start().await;
    Mock::given(path("/album/9"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"error": {"type": "DataException", "message": "no data", "code": 800}}),
        ))
        .mount(&server)
        .await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    load(&app.db).await;
    let (_, admin) = app.user("anna", "admin").await;
    let (status, body) = matching(&app, &admin, 1, json!({"deezer_album_id": 9})).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (404, Some("not_found"))
    );
    // Album 3 has only a missing track.
    for album in [3, 99] {
        let (status, _) = matching(&app, &admin, album, json!({"deezer_album_id": 9})).await;
        assert_eq!(status, 404);
    }
    let (status, _) = matching(&app, &admin, 1, json!({})).await;
    assert_eq!(status, 422);
    let (_, user) = app.user("bruno", "user").await;
    let (status, body) = matching(&app, &user, 1, json!({"deezer_album_id": 2})).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (403, Some("forbidden_permission"))
    );
}

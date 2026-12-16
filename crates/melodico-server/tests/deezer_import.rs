//! Step 4 of the import and "Restore from files", against a fake Deezer
//! (wiremock) and a scanned library of synthetic files: the album shows the values of Deezer, the
//! restore gives back those of the files and their cover, a second import keeps the values of the
//! first, the files never change, and the errors.

mod common;

use std::io::Cursor;

use common::TestApp;
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use synthlib::catalog::Tags;
use synthlib::format::{Tone, by_name, encode};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

const DIR: &str = "Synth Quartet/Night Lines";
const FILES: [(&str, &str, &str, u32); 2] = [
    ("01 Aurora.flac", "Aurora", "Synth Quartet feat. Ada Nox", 2),
    ("02 Ember.flac", "Ember", "Synth Quartet", 3),
];

/// Deezer with "Night Lines (Remastered)" (id 2): its two tracks, the second with a guest, its
/// artist with a picture, and a cover.
async fn deezer() -> MockServer {
    let server = MockServer::start().await;
    let album = json!({
        "id": 2, "title": "Night Lines (Remastered)", "release_date": "2021-04-09",
        "label": "Synthetic Records", "record_type": "album",
        "artist": {"id": 3, "name": "Synth Quartet"},
        "genres": {"data": [{"id": 129, "name": "Jazz"}]},
        "cover_xl": format!("{}/covers/2.jpg", server.uri()), "nb_tracks": 2
    });
    let tracks = json!({"total": 2, "data": [
        {"id": 10, "title": "Aurora", "duration": 2, "track_position": 1, "disk_number": 1,
         "isrc": null, "artist": {"id": 3, "name": "Synth Quartet"}},
        {"id": 11, "title": "Ember (feat. Mira Sol)", "duration": 3, "track_position": 2,
         "disk_number": 1, "isrc": null, "artist": {"id": 3, "name": "Synth Quartet"}},
    ]});
    let artist = json!({"id": 3, "name": "Synth Quartet",
                        "picture_xl": format!("{}/pictures/3.jpg", server.uri())});
    let found = json!({"total": 1, "data": [{"id": 2, "title": "Night Lines (Remastered)",
        "artist": {"id": 3, "name": "Synth Quartet"}, "nb_tracks": 2}]});
    let answers = [
        (
            "/search/album",
            ResponseTemplate::new(200).set_body_json(found),
        ),
        ("/album/2", ResponseTemplate::new(200).set_body_json(album)),
        (
            "/album/2/tracks",
            ResponseTemplate::new(200).set_body_json(tracks),
        ),
        (
            "/artist/3",
            ResponseTemplate::new(200).set_body_json(artist),
        ),
        (
            "/covers/2.jpg",
            ResponseTemplate::new(200).set_body_bytes(jpeg([200, 40, 40])),
        ),
        (
            "/pictures/3.jpg",
            ResponseTemplate::new(200).set_body_bytes(jpeg([40, 40, 200])),
        ),
    ];
    for (p, answer) in answers {
        Mock::given(path(p))
            .respond_with(answer)
            .mount(&server)
            .await;
    }
    server
}

fn jpeg(color: [u8; 3]) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    RgbImage::from_pixel(40, 40, Rgb(color))
        .write_to(&mut bytes, ImageFormat::Jpeg)
        .unwrap();
    bytes.into_inner()
}

/// The two files of "Night Lines", tagged, scanned; the id of the album.
async fn library(app: &TestApp) -> i64 {
    let dir = app.music_dir().join(DIR);
    std::fs::create_dir_all(&dir).unwrap();
    for (n, (name, title, artist, seconds)) in (1..).zip(FILES) {
        let file = dir.join(name);
        let tone = Tone {
            frequency: 300 + 50 * n,
            seconds,
        };
        encode(by_name("flac-16-44").unwrap(), tone, &file).unwrap();
        let tags = Tags {
            title: Some(title.to_owned()),
            artist: Some(artist.to_owned()),
            album: Some("Night Lines".to_owned()),
            track: Some(n),
            year: Some(2019),
            ..Tags::default()
        };
        synthlib::tags::write(&file, &tags, None).unwrap();
    }
    std::fs::write(dir.join("cover.jpg"), jpeg([40, 200, 40])).unwrap();
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    sqlx::query_scalar("SELECT id FROM albums")
        .fetch_one(app.db.read())
        .await
        .unwrap()
}

fn hashes(app: &TestApp) -> Vec<Vec<u8>> {
    let dir = app.music_dir().join(DIR);
    FILES
        .iter()
        .map(|(name, ..)| Sha256::digest(std::fs::read(dir.join(name)).unwrap()).to_vec())
        .collect()
}

async fn post(app: &TestApp, client: &reqwest::Client, url: &str, body: &Value) -> (u16, Value) {
    let response = client
        .post(app.url(url))
        .header("sec-fetch-site", "same-origin")
        .json(body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

/// The body of an import in `replace` mode with the cover, with the matches of step 3 as they come.
async fn import_body(app: &TestApp, client: &reqwest::Client, id: i64) -> Value {
    let (status, matched) = post(
        app,
        client,
        &format!("/api/albums/{id}/deezer/match"),
        &json!({"deezer_album_id": 2}),
    )
    .await;
    assert_eq!(status, 200, "{matched}");
    let mapping: Vec<Value> = matched["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| json!({"track_id": f["track_id"], "deezer_track_id": f["deezer_track_id"]}))
        .collect();
    json!({"deezer_album_id": 2, "mode": "replace", "use_cover": true, "mapping": mapping})
}

/// The album page, without what a listen changes.
async fn album(app: &TestApp, client: &reqwest::Client, id: i64) -> Value {
    let url = app.url(&format!("/api/albums/{id}"));
    client.get(url).send().await.unwrap().json().await.unwrap()
}

#[tokio::test]
async fn an_import_shows_deezer_and_a_restore_gives_back_the_files() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("anna", "admin").await;
    let (before, files) = (album(&app, &admin, id).await, hashes(&app));
    // Step 1, the search; step 2, the preview; step 3, the matches; step 4, the import.
    let (status, search) = post(
        &app,
        &admin,
        &format!("/api/albums/{id}/deezer/search"),
        &json!({}),
    )
    .await;
    assert_eq!(
        (status, &search["results"][0]["id"]),
        (200, &json!(2)),
        "{search}"
    );
    let body = json!({"deezer_album_id": 2, "mode": "replace"});
    let (status, preview) = post(
        &app,
        &admin,
        &format!("/api/albums/{id}/deezer/preview"),
        &body,
    )
    .await;
    assert_eq!(status, 200, "{preview}");
    let body = import_body(&app, &admin, id).await;
    let (status, imported) = post(
        &app,
        &admin,
        &format!("/api/albums/{id}/deezer/import"),
        &body,
    )
    .await;
    assert_eq!(status, 200, "{imported}");
    assert_eq!(
        imported,
        json!({"deezer_album_id": 2, "title": "Night Lines (Remastered)", "cover": true, "tracks": 2})
    );
    let after = album(&app, &admin, id).await;
    assert_eq!(
        [
            &after["title"],
            &after["artist"],
            &after["release_date"],
            &after["label"],
            &after["year"],
            &after["genres"][0]["name"],
            &after["deezer_id"]
        ],
        [
            &json!("Night Lines (Remastered)"),
            &json!("Synth Quartet"),
            &json!("2021-04-09"),
            &json!("Synthetic Records"),
            &json!(2021),
            &json!("Jazz"),
            &json!(2)
        ]
    );
    assert_ne!(after["cover_hash"], before["cover_hash"]);
    let ember = &after["discs"][0]["tracks"][1];
    assert_eq!(ember["title"], "Ember", "{ember}");
    assert_eq!(
        [&ember["artists"][0]["name"], &ember["guests"][0]["name"]],
        [&json!("Synth Quartet"), &json!("Mira Sol")]
    );
    let aurora = &after["discs"][0]["tracks"][0];
    assert_eq!(
        [&aurora["artists"][0]["name"], &aurora["guests"][0]["name"]],
        [&json!("Synth Quartet"), &json!("Ada Nox")],
        "Deezer names no guest: the one of the tags stays"
    );
    let picture: Option<String> =
        sqlx::query_scalar("SELECT image_ref FROM artists WHERE name = 'Synth Quartet'")
            .fetch_one(app.db.read())
            .await
            .unwrap();
    assert_eq!(picture.as_deref(), Some("3"));

    let (status, _) = post(
        &app,
        &admin,
        &format!("/api/albums/{id}/deezer/restore"),
        &json!({}),
    )
    .await;
    assert_eq!(status, 204);
    assert_eq!(album(&app, &admin, id).await, before);
    assert_eq!(hashes(&app), files, "the music files are untouched");
}

#[tokio::test]
async fn a_second_import_starts_from_the_files_and_keeps_every_value_of_the_first() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("anna", "admin").await;
    let (url, body) = (
        format!("/api/albums/{id}/deezer/import"),
        import_body(&app, &admin, id).await,
    );
    let (status, _) = post(&app, &admin, &url, &body).await;
    assert_eq!(status, 200);
    let first = album(&app, &admin, id).await;
    assert_eq!(first["label"], "Synthetic Records");
    let (_, preview) = post(
        &app,
        &admin,
        &format!("/api/albums/{id}/deezer/preview"),
        &json!({"deezer_album_id": 2}),
    )
    .await;
    let title = &preview["fields"][0];
    assert_eq!(
        [&title["file"], &title["outcome"]],
        [&json!("Night Lines"), &json!("replaced")],
        "{preview}"
    );
    let (status, _) = post(&app, &admin, &url, &body).await;
    assert_eq!(status, 200);
    assert_eq!(album(&app, &admin, id).await, first);
}

#[tokio::test]
async fn a_wrong_mapping_is_a_422_and_the_permission_is_needed() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("anna", "admin").await;
    let url = format!("/api/albums/{id}/deezer/import");
    let first: i64 = sqlx::query_scalar("SELECT min(id) FROM tracks")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    for mapping in [
        json!([{"track_id": 999, "deezer_track_id": 10}]),
        json!([{"track_id": first, "deezer_track_id": 99}]),
        json!([{"track_id": first, "deezer_track_id": 10}, {"track_id": first, "deezer_track_id": 11}]),
        json!([{"track_id": first, "deezer_track_id": 10}, {"track_id": first + 1, "deezer_track_id": 10}]),
    ] {
        let body = json!({"deezer_album_id": 2, "use_cover": false, "mapping": mapping});
        let (status, body) = post(&app, &admin, &url, &body).await;
        assert_eq!(status, 422, "{mapping}: {body}");
    }
    let body = json!({"deezer_album_id": 2, "use_cover": false, "mapping": []});
    let (status, _) = post(
        &app,
        &admin,
        &format!("/api/albums/{}/deezer/import", id + 99),
        &body,
    )
    .await;
    assert_eq!(status, 404);
    let (_, user) = app.user("bruno", "user").await;
    for url in [url, format!("/api/albums/{id}/deezer/restore")] {
        let (status, body) = post(&app, &user, &url, &body).await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (403, Some("forbidden_permission"))
        );
    }
    let imports: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deezer_imports")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(imports, 0);
}

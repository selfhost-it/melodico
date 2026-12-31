//! Step 4 of the import and "Restore from files", against a fake Deezer
//! (wiremock) and a scanned library of synthetic files: the album shows the values of Deezer, the
//! restore gives back those of the files and their cover, a second import keeps the values of the
//! first, the files never change, and the errors.

mod common;
#[path = "deezer_import/covers.rs"]
mod covers;
#[path = "deezer_import/portable.rs"]
mod portable;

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
        "artist": {"id": 3, "name": "SYNTH QUARTET"},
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
    let mut other = album.clone();
    other["id"] = json!(4);
    other["title"] = json!("Night Lines (Live)");
    other["label"] = Value::Null;
    other["release_date"] = json!("2025-11-02");
    let answers = [
        ("/album/4", ResponseTemplate::new(200).set_body_json(other)),
        (
            "/album/4/tracks",
            ResponseTemplate::new(200).set_body_json(&tracks),
        ),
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
    library_with_genre(app, None).await
}

async fn library_with_genre(app: &TestApp, genre: Option<&str>) -> i64 {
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
            genre: genre.map(str::to_owned),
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
    let text = melodico_core::metrics::metrics().render(&app.db);
    assert!(text.contains(r#"enrichment_items_total{kind="metadata",result="ok"}"#));
    assert!(text.contains(r#"enrichment_items_total{kind="cover",result="ok"}"#));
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
async fn comparing_after_a_rescan_shows_current_values_and_undo_survives_reimport() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library_with_genre(&app, Some("JAZZ")).await;
    let (_, admin) = app.user("anna", "admin").await;
    let (before, files) = (album(&app, &admin, id).await, hashes(&app));
    let url = format!("/api/albums/{id}/deezer");
    let body = import_body(&app, &admin, id).await;
    let (status, _) = post(&app, &admin, &format!("{url}/import"), &body).await;
    assert_eq!(status, 200);
    let first = album(&app, &admin, id).await;
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    let (status, preview) = post(&app, &admin, &format!("{url}/preview"), &body).await;
    assert_eq!(status, 200);
    for row in preview["fields"].as_array().unwrap() {
        assert_eq!(row["outcome"], "same", "{row}");
        assert_eq!(row["file"], row["result"]);
    }
    assert_eq!(preview["fields"][2]["file"], "2021-04-09");
    assert_eq!(preview["fields"][3]["file"], "Synthetic Records");
    assert_eq!(preview["fields"][1]["file"], "Synth Quartet");
    assert_eq!(preview["fields"][1]["deezer"], "SYNTH QUARTET");
    assert_eq!(preview["fields"][4]["file"], "JAZZ");
    assert_eq!(preview["fields"][4]["deezer"], "Jazz");
    let (status, _) = post(&app, &admin, &format!("{url}/import"), &body).await;
    assert_eq!(status, 200);
    assert_eq!(album(&app, &admin, id).await, first);
    let (status, _) = post(&app, &admin, &format!("{url}/restore"), &json!({})).await;
    assert_eq!(status, 204);
    assert_eq!(album(&app, &admin, id).await, before);
    assert_eq!(hashes(&app), files);
}

#[tokio::test]
async fn the_preview_predicts_the_actual_values_on_a_change_of_edition_and_mode() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("anna", "admin").await;
    let url = format!("/api/albums/{id}/deezer");
    let mut body = import_body(&app, &admin, id).await;
    for (edition, mode) in [(2, "replace"), (4, "replace"), (2, "fill")] {
        body["deezer_album_id"] = json!(edition);
        body["mode"] = json!(mode);
        let before = album(&app, &admin, id).await;
        let (status, preview) = post(&app, &admin, &format!("{url}/preview"), &body).await;
        assert_eq!(status, 200, "{preview}");
        let (status, _) = post(&app, &admin, &format!("{url}/import"), &body).await;
        assert_eq!(status, 200);
        let after = album(&app, &admin, id).await;
        let rows = &preview["fields"];
        for i in [0, 1, 3] {
            let field = rows[i]["field"].as_str().unwrap();
            assert_eq!(rows[i]["file"], before[field]);
            assert_eq!(rows[i]["result"], after[field]);
        }
        assert_eq!(
            rows[2]["result"].as_str().unwrap()[..4],
            after["year"].to_string()
        );
        assert_eq!(rows[4]["result"], after["genres"][0]["name"]);
        if edition == 4 {
            assert_eq!(rows[3]["outcome"], "replaced");
            assert!(after["label"].is_null());
        } else if mode == "fill" {
            assert_eq!(rows[0]["outcome"], "replaced");
            assert_eq!(after["title"], "Night Lines");
            assert_eq!(rows[2]["result"], "2019");
        }
    }
}

#[tokio::test]
async fn a_wrong_mapping_is_a_422_and_an_admin_is_needed() {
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
            (403, Some("forbidden"))
        );
    }
    let imports: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deezer_imports")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(imports, 0);
}

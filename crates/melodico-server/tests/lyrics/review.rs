use super::{AUDIO, MockServer, ResponseTemplate, configure, expect_one, request, setup};
use serde_json::{Value, json};
use std::fs;

#[tokio::test]
async fn colliding_audio_names_block_first_play_and_local_reads_until_the_rename() {
    let server = MockServer::start().await;
    let (app, _, client) = setup(&server, None).await;
    configure(&app, "automatic", "album").await;
    let other = "Synthetic/Collection/01 Test.MP3";
    sqlx::query("UPDATE tracks SET path=? WHERE id=2")
        .bind(other)
        .execute(app.db.write())
        .await
        .unwrap();
    fs::write(app.music_dir().join(other), b"synthetic").unwrap();
    let result = request(&app, &client, "play").await;
    assert_eq!(result["can_fetch"], false);
    assert_eq!(result["status"], "missing");
    assert!(server.received_requests().await.unwrap().is_empty());
    let file = app.music_dir().join(AUDIO).with_extension("txt");
    assert!(!file.exists());
    fs::write(&file, "Personal").unwrap();
    let second: Value = client
        .get(app.url("/api/tracks/2/lyrics"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(second["status"], "missing");
    fs::remove_file(&file).unwrap();
    sqlx::query("UPDATE tracks SET path='Synthetic/Collection/02 Test.mp3' WHERE id=2")
        .execute(app.db.write())
        .await
        .unwrap();
    expect_one(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false,"plainLyrics":"Synthetic"
        })),
    )
    .await;
    assert_eq!(request(&app, &client, "play").await["status"], "found");
    assert_eq!(fs::read_to_string(file).unwrap(), "Synthetic\n");
    app.stop().await;
}

#[tokio::test]
async fn playback_keeps_pending_lyrics_when_only_the_album_artist_identifies_the_song() {
    use crate::common::{Launch, TestApp};
    use synthlib::{
        catalog::Tags,
        format::{self, Tone},
    };
    use wiremock::{
        Mock,
        matchers::{method, query_param},
    };

    let server = MockServer::start().await;
    let app = TestApp::launch(Launch {
        lrclib: format!("{}/api/get", server.uri()).parse().unwrap(),
        ..Launch::default()
    })
    .await;
    let (_, listener) = app.user("listener", "listener").await;
    let (_, admin) = app.user("review", "admin").await;
    configure(&app, "automatic", "album").await;
    let file = app.music_dir().join(AUDIO);
    let lrc = file.with_extension("lrc");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let record = |seconds| {
        let tags = Tags {
            title: Some("Synthetic".to_owned()),
            album_artist: Some("Album credit".to_owned()),
            ..Tags::default()
        };
        format::encode(
            format::by_name("flac-16-44").unwrap(),
            Tone {
                frequency: 440,
                seconds,
            },
            &file,
        )
        .unwrap();
        synthlib::tags::write(&file, &tags, None).unwrap();
    };
    fs::create_dir(&lrc).unwrap();
    record(2);
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    Mock::given(method("GET"))
        .and(query_param("artist_name", "Album credit"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false,"syncedLyrics":"[00:00.900]Pending"
        })))
        .expect(1)
        .mount(&server)
        .await;
    let before = request(&app, &listener, "play").await;
    assert_eq!(before["lines"][0]["start"], 900);
    server.reset().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404))
        .expect(0)
        .mount(&server)
        .await;
    fs::remove_dir(&lrc).unwrap();
    fs::remove_file(&file).unwrap();
    record(4);
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    assert_eq!(request(&app, &listener, "play").await, before);
    assert_eq!(
        request(&app, &admin, "read").await["timing_warning_ms"],
        2000
    );
    melodico_scanner::lyrics::retry(&app.db, &app.music_dir())
        .await
        .unwrap();
    assert_eq!(fs::read_to_string(lrc).unwrap(), "[00:00.900]Pending\n");
    app.stop().await;
}

async fn reviewed_track(server: &MockServer) -> crate::common::TestApp {
    use crate::common::{Launch, TestApp};
    use melodico_core::settings;
    use synthlib::{
        catalog::Tags,
        format::{self, Tone},
    };

    let app = TestApp::launch(Launch {
        lrclib: format!("{}/api/get", server.uri()).parse().unwrap(),
        ..Launch::default()
    })
    .await;
    configure(&app, "automatic", "album").await;
    settings::save(
        &app.db,
        &[("storage.music.metadata", json!("album").to_string())],
    )
    .await
    .unwrap();
    let file = app.music_dir().join(AUDIO);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let tags = Tags {
        title: Some("Synthetic".to_owned()),
        artist: Some("Test".to_owned()),
        album: Some("Collection".to_owned()),
        ..Tags::default()
    };
    format::encode(
        format::by_name("flac-16-44").unwrap(),
        Tone {
            frequency: 440,
            seconds: 4,
        },
        &file,
    )
    .unwrap();
    synthlib::tags::write(&file, &tags, None).unwrap();
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    app
}

async fn timed_response(server: &MockServer, text: &str) {
    use wiremock::{Mock, matchers::method};
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false,"syncedLyrics":text
        })))
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_database_confirmation_survives_renaming_the_audio_before_the_next_scan() {
    use crate::common::http::send_json;
    use melodico_core::library::lyrics;
    use reqwest::Method;

    let server = MockServer::start().await;
    let app = reviewed_track(&server).await;
    let file = app.music_dir().join(AUDIO);
    let lrc = file.with_extension("lrc");
    let (_, listener) = app.user("listener", "listener").await;
    let (_, admin) = app.user("review", "admin").await;
    timed_response(&server, "[00:01]Earlier").await;
    assert_eq!(
        request(&app, &listener, "play").await["lines"][0]["start"],
        1000
    );
    assert!(file.parent().unwrap().join("melodico.json").exists());
    server.reset().await;
    configure(&app, "on_demand", "data").await;
    timed_response(&server, "[00:02]Updated").await;
    let (status, preview) = send_json(
        &app,
        &admin,
        Method::POST,
        "/api/tracks/1/lyrics/preview",
        None,
    )
    .await;
    assert_eq!(status, 200);
    let accepted = json!({"token":preview["token"],"replace_without_backup":true});
    assert_eq!(
        send_json(
            &app,
            &admin,
            Method::POST,
            "/api/tracks/1/lyrics/confirm",
            Some(accepted)
        )
        .await
        .0,
        200
    );
    server.reset().await;
    let before = lyrics::source(&app.db, 1).await.unwrap();
    assert_eq!(
        request(&app, &listener, "read").await["lines"][0]["start"],
        2000
    );
    fs::rename(&file, file.with_file_name("02.flac")).unwrap();
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    assert_eq!(
        request(&app, &listener, "read").await["lines"][0]["start"],
        2000
    );
    assert_eq!(
        lyrics::source(&app.db, 1).await.unwrap().updated_at,
        before.updated_at
    );
    assert_eq!(fs::read_to_string(&lrc).unwrap(), "[00:01.000]Earlier\n");
    fs::write(&lrc, "[00:03]Correction").unwrap();
    assert_eq!(
        request(&app, &listener, "read").await["lines"][0]["start"],
        3000
    );
    assert!(server.received_requests().await.unwrap().is_empty());
    app.stop().await;
}

#[path = "renumbering.rs"]
mod renumbering;

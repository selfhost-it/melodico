use super::{AUDIO, MockServer, Value, fs, json, request, reviewed_track, timed_response};
use crate::common::http::send_json;
use reqwest::Method;
use wiremock::{Mock, ResponseTemplate, matchers::method};

fn second_file(file: &std::path::Path) {
    use synthlib::{
        catalog::Tags,
        format::{self, Tone},
    };
    format::encode(
        format::by_name("flac-16-44").unwrap(),
        Tone {
            frequency: 620,
            seconds: 2,
        },
        file,
    )
    .unwrap();
    let tags = Tags {
        title: Some("Other".to_owned()),
        artist: Some("Another".to_owned()),
        album: Some("Another album".to_owned()),
        ..Tags::default()
    };
    synthlib::tags::write(file, &tags, None).unwrap();
}

#[tokio::test]
async fn the_original_name_cannot_expose_or_replace_a_renamed_tracks_lyrics() {
    let server = MockServer::start().await;
    let app = reviewed_track(&server).await;
    let file = app.music_dir().join(AUDIO);
    let lrc = file.with_extension("lrc");
    let (_, listener) = app.user("listener", "listener").await;
    let (_, admin) = app.user("review", "admin").await;
    timed_response(&server, "[00:01]Earlier").await;
    assert_eq!(request(&app, &listener, "play").await["status"], "found");
    server.reset().await;
    fs::rename(&file, file.with_file_name("02.flac")).unwrap();
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    second_file(&file);
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    let other: i64 = sqlx::query_scalar("SELECT id FROM tracks WHERE path=?")
        .bind(AUDIO)
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_ne!(other, 1);
    fs::write(&lrc, "[00:03]Correction").unwrap();
    assert_eq!(
        request(&app, &listener, "read").await["lines"][0]["start"],
        3000
    );
    let uri = format!("/api/tracks/{other}/lyrics");
    for (method, suffix) in [(Method::GET, ""), (Method::POST, "?trigger=play")] {
        let (status, data) = send_json(&app, &admin, method, &format!("{uri}{suffix}"), None).await;
        assert_eq!(status, 200);
        assert_eq!(data["status"], "missing");
        assert_eq!(data["lines"], json!([]));
        assert_eq!(data["can_fetch"], false);
        assert_eq!(data["can_search"], false);
    }
    assert_eq!(
        send_json(&app, &admin, Method::POST, &format!("{uri}/preview"), None)
            .await
            .0,
        409
    );
    let (_, key) = app.app_key(&listener).await;
    let url =
        format!("/rest/getLyricsBySongId.view?v=1.16.1&c=test&apiKey={key}&id=tr-{other}&f=json");
    let data: Value = app.get(&url).await.json().await.unwrap();
    assert_eq!(
        data["subsonic-response"]["lyricsList"]["structuredLyrics"],
        json!([])
    );
    assert!(server.received_requests().await.unwrap().is_empty());
    assert_eq!(fs::read_to_string(&lrc).unwrap(), "[00:03]Correction");
    app.stop().await;
}

#[tokio::test]
async fn a_reserved_name_still_allows_the_tracks_own_reference_but_never_a_fallback() {
    for instrumental in [false, true] {
        let server = MockServer::start().await;
        let app = reviewed_track(&server).await;
        let (_, listener) = app.user("listener", "listener").await;
        let (_, admin) = app.user("review", "admin").await;
        let first = app.music_dir().join(AUDIO);
        let second = first.with_file_name("02.flac");
        let text = second.with_extension("txt");
        timed_response(&server, "[00:01]Earlier").await;
        assert_eq!(request(&app, &listener, "play").await["status"], "found");
        server.reset().await;
        second_file(&second);
        melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
            .await
            .unwrap();
        let other: i64 = sqlx::query_scalar("SELECT id FROM tracks WHERE id<>1")
            .fetch_one(app.db.read())
            .await
            .unwrap();
        let uri = format!("/api/tracks/{other}/lyrics");
        let response = if instrumental {
            json!({"instrumental":true})
        } else {
            json!({"instrumental":false,"plainLyrics":"Second"})
        };
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(response))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            send_json(&app, &admin, Method::POST, &uri, None).await.0,
            200
        );
        server.reset().await;
        fs::rename(&first, first.with_file_name("03.flac")).unwrap();
        melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
            .await
            .unwrap();
        fs::rename(&second, &first).unwrap();
        melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
            .await
            .unwrap();
        if !instrumental {
            fs::write(&text, "Correction").unwrap();
        }
        let (_, data) = send_json(&app, &admin, Method::GET, &uri, None).await;
        assert_eq!(data["can_search"], false);
        assert_eq!(data["can_fetch"], false);
        if instrumental {
            assert_eq!(data["status"], "instrumental");
            assert_eq!(data["lines"], json!([]));
        } else {
            assert_eq!(data["lines"][0]["value"], "Correction");
            let (_, key) = app.app_key(&listener).await;
            let url = format!(
                "/rest/getLyricsBySongId.view?v=1.16.1&c=test&apiKey={key}&id=tr-{other}&f=json"
            );
            let data: Value = app.get(&url).await.json().await.unwrap();
            let entry = &data["subsonic-response"]["lyricsList"]["structuredLyrics"][0];
            assert_eq!(entry["line"][0]["value"], "Correction");
            fs::remove_file(text).unwrap();
            let (_, saved) = send_json(&app, &admin, Method::GET, &uri, None).await;
            assert_eq!(saved["lines"][0]["value"], "Second");
        }
        assert_eq!(
            send_json(&app, &admin, Method::POST, &format!("{uri}/preview"), None)
                .await
                .0,
            409
        );
        assert!(server.received_requests().await.unwrap().is_empty());
        assert_eq!(
            fs::read_to_string(first.with_extension("lrc")).unwrap(),
            "[00:01.000]Earlier\n"
        );
        app.stop().await;
    }
}

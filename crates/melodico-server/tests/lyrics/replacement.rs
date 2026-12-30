use super::{AUDIO, MockServer, ResponseTemplate, SONG, configure, expect_one, request, setup};
use crate::common::{TestApp, http::send_json};
use reqwest::{Client, Method};
use serde_json::{Value, json};
use std::fs;

async fn post(app: &TestApp, client: &Client, action: &str, body: Option<Value>) -> (u16, Value) {
    send_json(app, client, Method::POST, &format!("{SONG}/{action}"), body).await
}

async fn proposal(app: &TestApp, admin: &Client, server: &MockServer) -> Value {
    expect_one(
        server,
        ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false,"syncedLyrics":"[00:03.01]Synthetic result"
        })),
    )
    .await;
    let (status, preview) = post(app, admin, "preview", None).await;
    assert_eq!(status, 200, "{preview}");
    assert_eq!(preview["lines"][0]["start"], 3010);
    json!({"token":preview["token"],"replace_without_backup":true})
}

#[tokio::test]
async fn preview_never_mutates_and_only_the_admin_can_confirm_once() {
    let server = MockServer::start().await;
    let (app, user, listener) = setup(&server, None).await;
    let (_, admin) = app.user("review", "admin").await;
    configure(&app, "on_demand", "album").await;
    let audio = app.music_dir().join(AUDIO);
    let path = audio.with_extension("lrc");
    fs::write(&path, "[00:00]Original").unwrap();
    let body = proposal(&app, &admin, &server).await;
    assert_eq!(fs::read_to_string(&path).unwrap(), "[00:00]Original");
    assert_eq!(request(&app, &listener, "read").await["source"], "album");
    sqlx::query(
        r#"UPDATE users SET role='user',perm_overrides='{"edit_metadata":true}' WHERE id=?"#,
    )
    .bind(user)
    .execute(app.db.write())
    .await
    .unwrap();
    for action in ["preview", "confirm"] {
        assert_eq!(
            post(&app, &listener, action, Some(body.clone())).await.0,
            403
        );
    }
    let (status, result) = post(&app, &admin, "confirm", Some(body.clone())).await;
    assert_eq!(status, 200, "{result}");
    assert_eq!(result["source"], "lrclib");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "[00:03.010]Synthetic result\n"
    );
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 2);
    assert_eq!(fs::read(&audio).unwrap(), b"synthetic");
    assert_eq!(post(&app, &admin, "confirm", Some(body)).await.0, 409);
    app.stop().await;
}

#[tokio::test]
async fn stale_or_declined_confirmations_preserve_the_file_and_cache() {
    for change in [true, false] {
        let server = MockServer::start().await;
        let (app, _, _) = setup(&server, None).await;
        let (_, admin) = app.user("review", "admin").await;
        configure(&app, "on_demand", "album").await;
        let path = app.music_dir().join(AUDIO).with_extension("lrc");
        fs::write(&path, "[00:00]Original").unwrap();
        let mut body = proposal(&app, &admin, &server).await;
        if change {
            fs::write(&path, "[00:00]Original\n").unwrap();
        } else {
            body["replace_without_backup"] = json!(false);
        }
        let before = fs::read(&path).unwrap();
        assert_eq!(post(&app, &admin, "confirm", Some(body)).await.0, 409);
        assert_eq!(fs::read(&path).unwrap(), before);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM track_lyrics")
            .fetch_one(app.db.read())
            .await
            .unwrap();
        assert_eq!(count, 0);
        app.stop().await;
    }
}

#[tokio::test]
async fn confirmed_database_edit_wins_until_an_external_change() {
    let server = MockServer::start().await;
    let (app, _, listener) = setup(&server, None).await;
    let (_, admin) = app.user("review", "admin").await;
    configure(&app, "automatic", "data").await;
    let path = app.music_dir().join(AUDIO).with_extension("lrc");
    fs::write(&path, "[00:00]Original").unwrap();
    let body = proposal(&app, &admin, &server).await;
    assert_eq!(post(&app, &admin, "confirm", Some(body)).await.0, 200);
    assert_eq!(fs::read_to_string(&path).unwrap(), "[00:00]Original");
    assert_eq!(
        request(&app, &listener, "play").await["lines"][0]["start"],
        3010
    );
    fs::write(&path, "[00:02]Edit").unwrap();
    assert_eq!(
        request(&app, &listener, "read").await["lines"][0]["start"],
        2000
    );
    app.stop().await;
}

#[tokio::test]
async fn a_listener_can_trigger_automatic_creation_but_cannot_request_a_file_by_hand() {
    for trigger in ["play", "fetch"] {
        let server = MockServer::start().await;
        let (app, _, client) = setup(&server, None).await;
        configure(&app, "automatic", "album").await;
        expect_one(
            &server,
            ResponseTemplate::new(200).set_body_json(json!({
                "instrumental":false,"plainLyrics":"Synthetic plain"
            })),
        )
        .await;
        assert_eq!(request(&app, &client, trigger).await["status"], "found");
        let text = app.music_dir().join(AUDIO).with_extension("txt");
        assert_eq!(text.exists(), trigger == "play");
        assert!(!text.parent().unwrap().join("melodico.json").exists());
        app.stop().await;
    }
}

#[tokio::test]
async fn a_local_file_appearing_during_playback_lookup_takes_priority() {
    let server = MockServer::start().await;
    let (app, _, client) = setup(&server, None).await;
    configure(&app, "automatic", "album").await;
    let path = app.music_dir().join(AUDIO).with_extension("txt");
    let file = path.clone();
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .respond_with(move |_: &wiremock::Request| {
            fs::write(&file, "Local edit").unwrap();
            ResponseTemplate::new(200).set_body_json(json!({
                "instrumental":false,"syncedLyrics":"[00:03.01]Synthetic result"
            }))
        })
        .expect(1)
        .mount(&server)
        .await;
    let result = request(&app, &client, "play").await;
    assert_eq!(result["source"], "album");
    assert_eq!(result["lines"][0]["value"], "Local edit");
    assert_eq!(fs::read_to_string(&path).unwrap(), "Local edit");
    assert!(!path.with_extension("lrc").exists());
    app.stop().await;
}

#[tokio::test]
async fn no_result_failure_and_disabled_lookup_keep_the_local_lyrics() {
    for (response, status) in [(404, 404), (502, 503), (0, 409)] {
        let server = MockServer::start().await;
        let (app, _, listener) = setup(&server, None).await;
        let (_, admin) = app.user("review", "admin").await;
        let path = app.music_dir().join(AUDIO).with_extension("lrc");
        if response == 0 {
            configure(&app, "off", "album").await;
        } else {
            configure(&app, "on_demand", "album").await;
            expect_one(&server, ResponseTemplate::new(response)).await;
        }
        assert_eq!(request(&app, &listener, "play").await["status"], "missing");
        fs::write(&path, "[00:01]Original").unwrap();
        let before = request(&app, &listener, "read").await;
        assert!(server.received_requests().await.unwrap().is_empty());
        assert_eq!(post(&app, &admin, "preview", None).await.0, status);
        assert_eq!(request(&app, &listener, "play").await, before);
        assert_eq!(fs::read_to_string(path).unwrap(), "[00:01]Original");
        if response == 0 {
            assert!(server.received_requests().await.unwrap().is_empty());
        }
        app.stop().await;
    }
}

#[tokio::test]
async fn only_an_admin_gets_the_warning_and_may_refresh_a_flagged_lrc() {
    let server = MockServer::start().await;
    let (app, _, listener) = setup(&server, None).await;
    let (_, admin) = app.user("review", "admin").await;
    configure(&app, "automatic", "album").await;
    expect_one(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false,"syncedLyrics":"[00:01]Original"
        })),
    )
    .await;
    request(&app, &listener, "play").await;
    server.reset().await;
    sqlx::query("UPDATE track_lyrics SET duration_ms=538999 WHERE track_id=1")
        .execute(app.db.write())
        .await
        .unwrap();
    let data = request(&app, &listener, "play").await;
    assert_eq!(data["can_search"], false);
    assert!(data.get("timing_warning_ms").is_none());
    let data = request(&app, &admin, "read").await;
    assert_eq!(data["can_search"], true);
    assert_eq!(data["timing_warning_ms"], 1001);
    let path = app.music_dir().join(AUDIO).with_extension("lrc");
    assert_eq!(fs::read_to_string(&path).unwrap(), "[00:01.000]Original\n");
    let body = proposal(&app, &admin, &server).await;
    let (status, result) = post(&app, &admin, "confirm", Some(body)).await;
    assert_eq!(status, 200);
    assert!(result.get("timing_warning_ms").is_none());
    configure(&app, "off", "data").await;
    let (_, key) = app.app_key(&listener).await;
    let url = format!("/rest/getLyricsBySongId.view?v=1.16.1&c=test&apiKey={key}&id=tr-1&f=json");
    let result: Value = app.get(&url).await.json().await.unwrap();
    let lyrics = &result["subsonic-response"]["lyricsList"]["structuredLyrics"][0];
    assert_eq!(lyrics["line"][0]["start"], 3010);
    app.stop().await;
}

#[tokio::test]
async fn a_denied_replacement_keeps_the_original_and_serves_the_saved_result() {
    let server = MockServer::start().await;
    let (app, _, listener) = setup(&server, None).await;
    let (_, admin) = app.user("review", "admin").await;
    configure(&app, "on_demand", "album").await;
    let path = app.music_dir().join(AUDIO).with_extension("lrc");
    let other = path.with_extension("other");
    fs::write(&path, "[00:00]Original").unwrap();
    // The publisher refuses to replace a file with another hard link.
    fs::hard_link(&path, &other).unwrap();
    let body = proposal(&app, &admin, &server).await;
    assert_eq!(post(&app, &admin, "confirm", Some(body)).await.0, 200);
    assert_eq!(fs::read_to_string(&path).unwrap(), "[00:00]Original");
    assert_eq!(fs::read_to_string(other).unwrap(), "[00:00]Original");
    assert!(!path.with_extension("lrc.bak").exists());
    let saved = request(&app, &listener, "read").await;
    assert_eq!(saved["lines"][0]["start"], 3010);
    let problems = melodico_scanner::lyrics::issues(&app.db).await.unwrap();
    assert_eq!(problems[0].kind, "lyrics_changed");
    app.stop().await;
}

#[tokio::test]
async fn changing_destination_invalidates_a_preview() {
    let server = MockServer::start().await;
    let (app, _, listener) = setup(&server, None).await;
    let (_, admin) = app.user("review", "admin").await;
    configure(&app, "on_demand", "data").await;
    let path = app.music_dir().join(AUDIO).with_extension("lrc");
    fs::write(&path, "[00:00]Original").unwrap();
    let body = proposal(&app, &admin, &server).await;
    configure(&app, "on_demand", "album").await;
    assert_eq!(post(&app, &admin, "confirm", Some(body)).await.0, 409);
    assert_eq!(fs::read_to_string(&path).unwrap(), "[00:00]Original");
    assert_eq!(
        request(&app, &listener, "read").await["lines"][0]["start"],
        0
    );
    app.stop().await;
}

#[tokio::test]
async fn confirming_a_plain_version_preserves_the_old_lrc_and_follows_edits_to_the_txt() {
    let server = MockServer::start().await;
    let (app, _, listener) = setup(&server, None).await;
    let (_, admin) = app.user("review", "admin").await;
    configure(&app, "on_demand", "album").await;
    let lrc = app.music_dir().join(AUDIO).with_extension("lrc");
    let txt = lrc.with_extension("txt");
    fs::write(&lrc, "[00:00]Original").unwrap();
    for (text, replace) in [("Plain", false), ("Updated", true)] {
        expect_one(
            &server,
            ResponseTemplate::new(200).set_body_json(json!({
                "instrumental":false,"plainLyrics":text
            })),
        )
        .await;
        let (status, preview) = post(&app, &admin, "preview", None).await;
        assert_eq!(status, 200);
        assert_eq!(preview["replaces_file"], replace);
        let body = json!({"token":preview["token"],"replace_without_backup":true});
        assert_eq!(post(&app, &admin, "confirm", Some(body)).await.0, 200);
        assert_eq!(fs::read_to_string(&lrc).unwrap(), "[00:00]Original");
        assert_eq!(fs::read_to_string(&txt).unwrap().trim(), text);
        assert_eq!(
            request(&app, &listener, "read").await["lines"][0]["value"],
            text
        );
        fs::write(&txt, "Correction").unwrap();
        assert_eq!(
            request(&app, &listener, "read").await["lines"][0]["value"],
            "Correction"
        );
        server.reset().await;
    }
    app.stop().await;
}

#[tokio::test]
async fn a_preview_checks_the_actual_renamed_reference_before_database_confirmation() {
    let server = MockServer::start().await;
    let (app, _, listener) = setup(&server, None).await;
    let (_, admin) = app.user("review", "admin").await;
    configure(&app, "on_demand", "data").await;
    let path = "Synthetic/Collection/old.lrc";
    let linked = app.music_dir().join(path);
    fs::write(&linked, "[00:00]Original").unwrap();
    // Simulate the scanner's binding to the original filename in the album document.
    sqlx::query(
        "INSERT INTO track_lyrics(track_id,fingerprint,body,preferred_path,origin)
        SELECT id,fingerprint,?,?,'album' FROM tracks WHERE id=1",
    )
    .bind(json!([{"start":0,"value":"Original"}]).to_string())
    .bind(path)
    .execute(app.db.write())
    .await
    .unwrap();
    let body = proposal(&app, &admin, &server).await;
    fs::write(&linked, "[00:00]Changed").unwrap();
    assert_eq!(post(&app, &admin, "confirm", Some(body)).await.0, 409);
    assert_eq!(
        request(&app, &listener, "read").await["lines"][0]["value"],
        "Changed"
    );
    server.reset().await;
    let body = proposal(&app, &admin, &server).await;
    assert_eq!(post(&app, &admin, "confirm", Some(body)).await.0, 200);
    assert_eq!(
        request(&app, &listener, "read").await["lines"][0]["start"],
        3010
    );
    fs::write(&linked, "[00:00]Later").unwrap();
    assert_eq!(
        request(&app, &listener, "read").await["lines"][0]["value"],
        "Later"
    );
    app.stop().await;
}

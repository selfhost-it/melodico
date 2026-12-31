//! Waveform calculation, cache and access to the music library.
mod common;
#[path = "common/marker.rs"]
mod marker;

use common::TestApp;
use reqwest::{Client, Response};
use serde_json::Value;

async fn get(app: &TestApp, client: &Client, track: i64) -> Response {
    client
        .get(app.url(&format!("/api/tracks/{track}/waveform")))
        .send()
        .await
        .unwrap()
}

async fn bars(app: &TestApp, client: &Client, track: i64) -> Value {
    let answer = get(app, client, track).await;
    assert_eq!(answer.status(), 200);
    let wave: Value = answer.json().await.unwrap();
    wave.get("bars").unwrap().clone()
}

#[tokio::test]
async fn listener_with_a_busy_transcoder_still_sees_the_marker_in_the_seventh_bar() {
    let app = TestApp::start().await;
    let file = marker::library(&app).await;
    let (id, client) = app.user("ada", "listener").await;
    // At 320 kbit/s a 540 s track keeps the only slot occupied until we read it.
    let stream = client
        .get(app.url("/api/tracks/1/stream?quality=320"))
        .send()
        .await
        .unwrap();
    assert_eq!(stream.status(), 200);
    let mut want = vec![0_u8; 56];
    want[6] = 100;
    assert_eq!(bars(&app, &client, 1).await, serde_json::json!(want));
    drop(stream);
    // A cached waveform survives broken audio until the scan reports a new fingerprint.
    std::fs::write(&file, b"broken").unwrap();
    assert_eq!(bars(&app, &client, 1).await, serde_json::json!(want));
    std::fs::remove_file(file).unwrap();
    assert_eq!(get(&app, &client, 1).await.status(), 404);
    assert_eq!(get(&app, &client, 999).await.status(), 404);
    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(get(&app, &client, 1).await.status(), 403);
    app.stop().await;
}

#[tokio::test]
async fn inaccessible_folder_hides_even_a_cached_waveform() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let app = TestApp::start().await;
    let file = marker::library(&app).await;
    let (_, client) = app.user("ada", "listener").await;
    let cached = bars(&app, &client, 1).await;
    assert_eq!(cached[6], 100);
    let folder = file.parent().unwrap();
    let permissions = fs::metadata(folder).unwrap().permissions();
    fs::set_permissions(folder, fs::Permissions::from_mode(0o600)).unwrap();
    // Root can still traverse the folder.
    let denied = file.try_exists().is_err();
    let response = get(&app, &client, 1).await;
    fs::set_permissions(folder, permissions).unwrap();
    if denied {
        assert_eq!(response.status(), 200);
        let wave: Value = response.json().await.unwrap();
        assert_eq!(wave, serde_json::json!({"bars": null}));
    }
    assert_eq!(bars(&app, &client, 1).await, cached);
    app.stop().await;
}

#[tokio::test]
async fn broken_audio_is_not_cached() {
    let app = TestApp::start().await;
    common::library::load(&app.db).await;
    common::library::write_files(&app.music_dir());
    let (_, client) = app.user("anna", "user").await;
    assert!(bars(&app, &client, 1).await.is_null());
    let file = app
        .music_dir()
        .join("Miles Davis/Kind of Blue/01 So What.flac");
    marker::tone(&file, "between(t,1,2)", 4, 44_100);
    assert_eq!(bars(&app, &client, 1).await[0], 100);
    app.stop().await;
}

#[tokio::test]
async fn replacing_a_file_changes_the_waveform_after_a_scan() {
    let app = TestApp::start().await;
    let (_, client) = app.user("noa", "listener").await;
    let dir = app.music_dir().join("Synth/Waveform");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("marker.flac");
    let mut previous = None;
    for (on, rate, at) in [
        ("between(t,1.1,1.9)", 44_100, 1),
        ("between(t,47.1,47.9)", 48_000, 47),
    ] {
        marker::tone(&file, on, 56, rate);
        melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
            .await
            .unwrap();
        let id: i64 =
            sqlx::query_scalar("SELECT id FROM tracks WHERE path='Synth/Waveform/marker.flac'")
                .fetch_one(app.db.read())
                .await
                .unwrap();
        if let Some(first) = previous {
            assert_eq!(id, first);
        }
        let mut want = vec![0_u8; 56];
        want[at] = 100;
        assert_eq!(bars(&app, &client, id).await, serde_json::json!(want));
        previous = Some(id);
    }
    app.stop().await;
}

#[tokio::test]
async fn each_format_distinguishes_an_early_tone_from_a_late_one() {
    use std::process::Command;
    use synthlib::format::{Encoder, FORMATS};

    let app = TestApp::start().await;
    let album = app.music_dir().join("Synth/Formats");
    std::fs::create_dir_all(&album).unwrap();
    let source = app.data_dir().join("source.flac");
    for (name, on) in [
        ("early", "between(t,0.5,1.5)"),
        ("late", "between(t,2.5,3.5)"),
    ] {
        marker::tone(&source, on, 4, 48_000);
        for format in FORMATS {
            let path = album.join(format!("{name}-{}.{}", format.name, format.ext));
            let (args, output) = match format.encoder {
                Encoder::Ffmpeg(args) => (args, path.clone()),
                Encoder::MonkeysAudio => {
                    (&["-c:a", "pcm_s16le"][..], app.data_dir().join("tmp.wav"))
                }
            };
            let encoded = Command::new("ffmpeg")
                .args(["-nostdin", "-v", "error", "-y", "-i"])
                .arg(&source)
                .args(["-ac", "2", "-ar"])
                .arg(format.sample_rate.to_string())
                .args(args)
                .arg(&output)
                .status()
                .unwrap();
            assert!(encoded.success(), "{}", format.name);
            if format.encoder == Encoder::MonkeysAudio {
                assert!(
                    Command::new("mac")
                        .arg(output)
                        .arg(&path)
                        .arg("-c2000")
                        .output()
                        .unwrap()
                        .status
                        .success()
                );
            }
        }
    }
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    let (_, client) = app.user("robin", "listener").await;
    for format in FORMATS {
        for (name, loud, quiet) in [("early", 14, 42), ("late", 42, 14)] {
            let path = format!("Synth/Formats/{name}-{}.{}", format.name, format.ext);
            let id: i64 = sqlx::query_scalar("SELECT id FROM tracks WHERE path=?")
                .bind(&path)
                .fetch_one(app.db.read())
                .await
                .unwrap();
            let wave = bars(&app, &client, id).await;
            let values = wave.as_array().unwrap_or_else(|| panic!("{path}"));
            assert_eq!(values.len(), 56, "{path}");
            assert!(values.iter().all(|v| v.as_u64().unwrap() <= 100));
            assert!(values[loud].as_u64().unwrap() > 90, "{path}");
            assert_eq!(values[quiet], 0, "{path}");
        }
    }
    app.stop().await;
}

async fn request(
    app: &TestApp,
    exe: &std::path::Path,
    cookie: &str,
    path: &str,
) -> axum::response::Response {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let mut state = app.state.clone();
    state.ffmpeg_path = exe.to_owned();
    let req = Request::builder()
        .uri(path)
        .header("cookie", cookie)
        .body(Body::empty())
        .unwrap();
    let res = melodico_server::app(state).oneshot(req).await.unwrap();
    assert_eq!(res.status(), 200);
    res
}

async fn in_process(app: &TestApp, exe: &std::path::Path, cookie: &str) -> Value {
    let answer = request(app, exe, cookie, "/api/tracks/1/waveform").await;
    let body = axum::body::to_bytes(answer.into_body(), 1024)
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[tokio::test]
async fn closing_a_panel_leaves_one_calculation_and_a_free_transcode_slot() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;
    use tokio::time::{sleep, timeout};
    let app = TestApp::in_process(common::Launch::default()).await;
    marker::library(&app).await;
    let (anna, _) = app.user("anna", "listener").await;
    let (bob, _) = app.user("bob", "listener").await;
    let first = app.cookie(anna, None, None).await;
    let second = app.cookie(bob, None, None).await;
    let exe = app.data_dir().join("decoder");
    // A missing executable returns null and leaves no failure in the cache.
    assert_eq!(
        in_process(&app, &exe, &first).await,
        serde_json::json!({"bars":null})
    );
    let started = exe.with_extension("started");
    let release = exe.with_extension("release");
    fs::write(
        &exe,
        r#"#!/bin/sh
echo start >> "$0.started"
while [ ! -f "$0.release" ]; do sleep 0.05; done
echo lavfi.astats.Overall.RMS_level=-10
"#,
    )
    .unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    {
        let first = in_process(&app, &exe, &first);
        tokio::pin!(first);
        tokio::select! {
            result=&mut first=>panic!("early answer {result}"),
            result=timeout(Duration::from_secs(5), async {
                while !started.exists() {sleep(Duration::from_millis(10)).await;}
            })=>result.unwrap(),
        }
    }
    // The first HTTP request has gone away. The next one must wait for the same
    // calculation, and an independent transcode must still be admitted.
    {
        let next = in_process(&app, &exe, &second);
        tokio::pin!(next);
        assert!(
            timeout(Duration::from_millis(100), &mut next)
                .await
                .is_err()
        );
        let text = melodico_core::metrics::metrics().render(&app.db);
        assert!(text.contains(r#"cache_waiting{cache="waveform"}"#));
        assert!(text.contains(r#"cache_builds_active{cache="waveform"}"#));
        let stream = request(&app, &exe, &second, "/api/tracks/1/stream?quality=320").await;
        assert_eq!(stream.headers()["x-melodico-stream"], "mp3_320");
        fs::write(release, b"").unwrap();
        assert_eq!(
            timeout(Duration::from_secs(5), next).await.unwrap()["bars"][0],
            100
        );
        assert_eq!(fs::read_to_string(started).unwrap(), "start\n");
        drop(stream);
    }
    app.stop().await;
}

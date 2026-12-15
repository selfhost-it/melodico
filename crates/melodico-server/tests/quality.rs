//! The quality policy on `GET /api/tracks/{id}/stream`: users of each maximum quality,
//! with what the web player asks for and supports.

mod common;

use std::process::Command;

use common::TestApp;
use common::library::{load, write_files};
use serde_json::Value;

/// The library, with "So What" (track 1, FLAC) a real FLAC file of 2 s; "Sinnerman" (track 3) is
/// an MP3 of 320 kbit/s.
async fn library(app: &TestApp) {
    load(&app.db).await;
    write_files(&app.music_dir());
    let path = app
        .music_dir()
        .join("Miles Davis/Kind of Blue/01 So What.flac");
    let made = Command::new("ffmpeg")
        .args([
            "-v", "error", "-y", "-f", "lavfi", "-i", "sine=d=2", "-c:a", "flac",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
}

/// A user of maximum quality `max`, signed in.
async fn user(app: &TestApp, name: &str, max: &str) -> reqwest::Client {
    let (id, client) = app.user(name, "user").await;
    sqlx::query("UPDATE users SET max_quality = ? WHERE id = ?")
        .bind(max)
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    client
}

/// The status, `X-Melodico-Stream` and `Content-Type` of the stream of `track` with `query`; the
/// stream is dropped, so its transcode slot is free again.
async fn plays(client: &reqwest::Client, app: &TestApp, track: i64, query: &str) -> String {
    let url = app.url(&format!("/api/tracks/{track}/stream?{query}"));
    let response = client.get(url).send().await.unwrap();
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .map_or("-", |value| value.to_str().unwrap())
            .to_owned()
    };
    if response.status() == 200 {
        assert_eq!(
            header("x-melodico-duration"),
            if track == 1 { "540.000" } else { "600.000" }
        );
    }
    let status = response.status();
    let (stream, kind) = (header("x-melodico-stream"), header("content-type"));
    if stream == "original" {
        assert_eq!(header("cache-control"), "private, no-cache");
    }
    if status != 200 {
        let error: Value = response.json().await.unwrap();
        return format!(
            "{} {}",
            status.as_u16(),
            error["error"]["code"].as_str().unwrap()
        );
    }
    format!("{stream} {kind}")
}

#[tokio::test]
async fn each_maximum_quality_gets_its_stream() {
    let app = TestApp::start().await;
    library(&app).await;
    let original = user(&app, "anna", "original").await;
    let k320 = user(&app, "bruno", "320").await;
    let k128 = user(&app, "carla", "128").await;
    let cases = [
        (&original, 1, "", "original audio/flac"),
        (&original, 1, "quality=auto&opus=ogg", "original audio/flac"),
        (&original, 1, "quality=320", "mp3_320 audio/mpeg"),
        (&original, 1, "quality=128&opus=webm", "opus_128 audio/webm"),
        (&original, 1, "quality=128&opus=none", "mp3_128 audio/mpeg"),
        (&k320, 1, "", "mp3_320 audio/mpeg"),
        (&k320, 1, "quality=original&opus=ogg", "mp3_320 audio/mpeg"),
        (&k320, 1, "quality=128&opus=ogg", "opus_128 audio/ogg"),
        (&k320, 3, "opus=ogg", "original audio/mpeg"),
        (&k128, 1, "opus=ogg", "opus_128 audio/ogg"),
        (&k128, 1, "opus=webm", "opus_128 audio/webm"),
        (&k128, 1, "", "mp3_128 audio/mpeg"),
        (&k128, 1, "quality=original", "mp3_128 audio/mpeg"),
        (&k128, 3, "quality=auto&opus=none", "mp3_128 audio/mpeg"),
        // A browser that cannot decode the file gets a transcode.
        (&original, 1, "unplayable=flac", "mp3_320 audio/mpeg"),
        (&original, 1, "unplayable=aiff", "original audio/flac"),
    ];
    for (client, track, query, expected) in cases {
        assert_eq!(
            plays(client, &app, track, query).await,
            expected,
            "{track}?{query}"
        );
    }
    app.stop().await;
}

#[tokio::test]
async fn without_ffmpeg_only_the_original_maximum_plays_lossless_files() {
    let app = TestApp::start_without_transcoding().await;
    library(&app).await;
    let original = user(&app, "dario", "original").await;
    let k320 = user(&app, "elena", "320").await;
    let k128 = user(&app, "franco", "128").await;
    let cases = [
        (&original, 1, "quality=128&opus=ogg", "original audio/flac"),
        (&k320, 1, "", "503 transcode_unavailable"),
        (&k320, 3, "", "original audio/mpeg"),
        (&k320, 3, "quality=128&opus=ogg", "original audio/mpeg"),
        (&k128, 1, "opus=ogg", "503 transcode_unavailable"),
        (&original, 1, "unplayable=flac", "original audio/flac"),
    ];
    for (client, track, query, expected) in cases {
        assert_eq!(
            plays(client, &app, track, query).await,
            expected,
            "{track}?{query}"
        );
    }
    app.stop().await;
}

#[tokio::test]
async fn a_new_maximum_quality_applies_at_the_next_request() {
    let app = TestApp::start().await;
    library(&app).await;
    let (id, client) = app.user("gina", "user").await;
    assert_eq!(plays(&client, &app, 1, "").await, "original audio/flac");
    sqlx::query("UPDATE users SET max_quality = '128' WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(plays(&client, &app, 1, "").await, "mp3_128 audio/mpeg");
    let unknown = plays(&client, &app, 1, "quality=256").await;
    assert_eq!(unknown, "400 bad_request");
    app.stop().await;
}

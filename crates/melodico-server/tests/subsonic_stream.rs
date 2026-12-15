//! `stream`, `download` and `hls.m3u8` on `/rest`: the quality policy from `maxBitRate`,
//! `format` and `timeOffset` within the user's maximum quality, the estimated length, the
//! downloads and who may make them.

mod common;

use std::path::Path;
use std::process::Command;

use common::TestApp;
use common::library::{load, write_files};
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
use serde_json::Value;

/// The library, with "So What" (track 1, FLAC) 540 s of silence but a tone of 440 Hz from 60 s to
/// 61 s, the marker; "Sinnerman" (track 3) is an MP3 of 320 kbit/s.
async fn library(app: &TestApp) {
    load(&app.db).await;
    write_files(&app.music_dir());
    let path = app
        .music_dir()
        .join("Miles Davis/Kind of Blue/01 So What.flac");
    let marker = "aevalsrc=exprs='if(between(t,60,61),0.5*sin(2*PI*440*t),0)':s=44100:d=540";
    let made = Command::new("ffmpeg")
        .args([
            "-v", "error", "-y", "-f", "lavfi", "-i", marker, "-c:a", "flac",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
}

/// A user of `role` and maximum quality `max`: its id and the parameters of a request of its app.
async fn app_of(app: &TestApp, name: &str, role: &str, max: &str) -> (i64, String) {
    let (id, client) = app.user(name, role).await;
    set(app, id, "max_quality", max).await;
    let (_, key) = app.app_key(&client).await;
    (id, format!("v=1.16.1&c=Symfonium&apiKey={key}"))
}

async fn set(app: &TestApp, user: i64, column: &str, value: &str) {
    let sql = format!("UPDATE users SET {column} = ? WHERE id = ?");
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(value)
        .bind(user)
        .execute(app.db.write())
        .await
        .unwrap();
}

async fn get(app: &TestApp, method: &str, query: &str) -> reqwest::Response {
    app.get(&format!("/rest/{method}?{query}")).await
}

/// What `stream` with `query` sends: `X-Melodico-Stream` and `Content-Type`, or the code of the
/// error of Subsonic. The stream is dropped, so its transcode slot is free again.
async fn plays(app: &TestApp, query: &str) -> String {
    let response = get(app, "stream", &format!("f=json&{query}")).await;
    assert_eq!(response.status(), 200, "{query}");
    let header = |name: &str| response.headers()[name].to_str().unwrap().to_owned();
    let kind = header("content-type");
    if kind == "application/json" {
        let body: Value = response.json().await.unwrap();
        return format!("error {}", body["subsonic-response"]["error"]["code"]);
    }
    format!("{} {kind}", header("x-melodico-stream"))
}

#[tokio::test]
async fn max_bit_rate_and_format_stay_within_the_maximum_quality() {
    let app = TestApp::start().await;
    library(&app).await;
    let (_, original) = app_of(&app, "anna", "user", "original").await;
    let (_, k320) = app_of(&app, "bruno", "user", "320").await;
    let (_, k128) = app_of(&app, "carla", "user", "128").await;
    let cases = [
        (&original, "id=tr-1", "original audio/flac"),
        (&original, "id=tr-1&format=mp3", "mp3_320 audio/mpeg"),
        (&original, "id=tr-1&format=opus", "opus_128 audio/ogg"),
        (&original, "id=tr-1&maxBitRate=128", "mp3_128 audio/mpeg"),
        (&original, "id=tr-1&maxBitRate=0", "original audio/flac"),
        (
            &original,
            "id=tr-1&maxBitRate=128&format=raw",
            "original audio/flac",
        ),
        (&original, "id=tr-1&format=flac", "original audio/flac"),
        (&original, "id=tr-3&format=mp3", "original audio/mpeg"),
        (&k320, "id=tr-1", "mp3_320 audio/mpeg"),
        (&k320, "id=tr-1&maxBitRate=1000", "mp3_320 audio/mpeg"),
        (&k320, "id=tr-1&format=raw", "error 50"),
        (&k320, "id=tr-3&maxBitRate=320", "original audio/mpeg"),
        (&k128, "id=tr-1&maxBitRate=320", "mp3_128 audio/mpeg"),
        (&k128, "id=tr-1&format=opus", "opus_128 audio/ogg"),
        (&k128, "id=tr-3", "mp3_128 audio/mpeg"),
        (&original, "", "error 10"),
        (&original, "id=tr-99", "error 70"),
        (&original, "id=tr-4", "error 70"),
        (&original, "id=1", "error 70"),
        (&original, "id=al-1", "error 70"),
        (&original, "id=tr-1&maxBitRate=high", "error 0"),
    ];
    for (params, query, expected) in cases {
        let query = format!("{params}&{query}");
        assert_eq!(plays(&app, &query).await, expected, "{query}");
    }
    let xml = get(&app, "stream.view", &format!("{k320}&id=tr-1&format=raw")).await;
    let text = xml.text().await.unwrap();
    assert!(text.contains(r#"<error code="50""#), "{text}");
    let hls = get(&app, "hls.m3u8", &format!("f=json&{original}&id=tr-1")).await;
    let body: Value = hls.json().await.unwrap();
    assert_eq!(body["subsonic-response"]["error"]["code"], 0);
    assert!(
        body["subsonic-response"]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("HLS")
    );
    app.stop().await;
}

/// When the first silence of the audio in `file` starts, in seconds, measured by ffprobe.
fn first_silence(file: &Path) -> f64 {
    let graph = format!("amovie={},silencedetect=noise=-40dB:d=0.2", file.display());
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-f", "lavfi", "-i", &graph])
        .args([
            "-show_entries",
            "frame_tags=lavfi.silence_start",
            "-of",
            "csv=p=0",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let starts = String::from_utf8(out.stdout).unwrap();
    let first = starts.lines().find(|line| !line.trim().is_empty());
    first.expect("a silence").trim().parse().unwrap()
}

#[tokio::test]
async fn time_offset_starts_a_transcode_at_the_marker() {
    let app = TestApp::start().await;
    library(&app).await;
    let (_, params) = app_of(&app, "dario", "user", "128").await;
    let query = format!("{params}&id=tr-1&format=mp3&timeOffset=60");
    let mut stream = get(&app, "stream", &query).await;
    assert_eq!(stream.headers()["x-melodico-stream"], "mp3_128");
    // About 6 s of MP3 at 128 kbit/s: the marker, then silence.
    let mut start = Vec::new();
    while start.len() < 100_000 {
        start.extend_from_slice(&stream.chunk().await.unwrap().expect("more audio"));
    }
    drop(stream);
    let output = app.data_dir().join("from-60.mp3");
    std::fs::write(&output, start).unwrap();
    // The marker lasts from 60 s to 61 s: its end, the first silence, is 1 s in.
    let silence = first_silence(&output);
    assert!(
        (silence - 1.0).abs() <= 0.5,
        "the stream starts {}s off",
        1.0 - silence
    );
    for offset in ["-1", "abc"] {
        let query = format!("f=json&{params}&id=tr-1&timeOffset={offset}");
        assert_eq!(plays(&app, &query).await, "error 0", "{offset}");
    }
    app.stop().await;
}

#[tokio::test]
async fn an_estimated_length_is_the_length_sent() {
    let app = TestApp::start().await;
    library(&app).await;
    let (_, params) = app_of(&app, "elena", "user", "128").await;
    // 40 s left at 128 kbit/s: 640 000 bytes.
    let query = format!("{params}&id=tr-1&timeOffset=500&estimateContentLength=true");
    let stream = get(&app, "stream", &query).await;
    assert_eq!(stream.headers()[CONTENT_LENGTH], "640000");
    assert_eq!(stream.bytes().await.unwrap().len(), 640_000);
    let without = get(&app, "stream", &format!("{params}&id=tr-1")).await;
    assert!(without.headers().get(CONTENT_LENGTH).is_none());
    app.stop().await;
}

#[tokio::test]
async fn downloads_need_the_library_and_the_permission() {
    let app = TestApp::start().await;
    library(&app).await;
    let (id, params) = app_of(&app, "franco", "user", "128").await;
    let file = std::fs::read(
        app.music_dir()
            .join("Miles Davis/Kind of Blue/01 So What.flac"),
    );
    let track = get(&app, "download.view", &format!("{params}&id=tr-1")).await;
    assert_eq!(track.status(), 200);
    assert_eq!(
        track.headers()[CONTENT_TYPE],
        "audio/flac",
        "the original file"
    );
    let disposition = track.headers()[CONTENT_DISPOSITION].to_str().unwrap();
    assert!(disposition.starts_with("attachment"), "{disposition}");
    assert_eq!(track.bytes().await.unwrap(), file.unwrap());
    let album = get(&app, "download", &format!("{params}&id=al-1")).await;
    assert_eq!(album.headers()[CONTENT_TYPE], "application/zip");
    assert!(album.bytes().await.unwrap().starts_with(b"PK"));

    let error = |query: String| {
        let app = &app;
        async move {
            let response = get(app, "download", &format!("f=json&{query}")).await;
            let body: Value = response.json().await.unwrap();
            body["subsonic-response"]["error"]["code"].clone()
        }
    };
    assert_eq!(error(format!("{params}&id=tr-99")).await, 70);
    assert_eq!(error(format!("{params}&id=ar-1")).await, 70);
    assert_eq!(error(params.clone()).await, 10);
    set(
        &app,
        id,
        "perm_overrides",
        r#"{"download_originals": false}"#,
    )
    .await;
    assert_eq!(error(format!("{params}&id=tr-1")).await, 50);
    set(&app, id, "perm_overrides", "{}").await;
    set(&app, id, "lib_music", "0").await;
    assert_eq!(error(format!("{params}&id=tr-1")).await, 50);
    let stream = format!("f=json&{params}&id=tr-1");
    assert_eq!(plays(&app, &stream).await, "error 50", "no stream either");
    app.stop().await;
}

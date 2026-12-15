//! Transcoded streams of a track: the profile the client asks for, the slots, the end of
//! ffmpeg with the client, and the offset.

mod common;

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::TestApp;
use common::library::{load, write_files};
use reqwest::header::{ACCEPT_RANGES, CONTENT_TYPE, RETRY_AFTER};
use serde_json::Value;

/// The library, with "So What" (track 1) 540 s of silence but a tone of 440 Hz from 60 s to
/// 61 s, the marker; the path of its file.
async fn library(app: &TestApp) -> PathBuf {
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
    path
}

/// The ffmpeg processes on `file` still alive: a zombie has no command line.
fn ffmpeg_on(file: &Path) -> usize {
    let needle = file.as_os_str().as_bytes();
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(Result::ok)
        .filter(|process| {
            std::fs::read(process.path().join("cmdline"))
                .is_ok_and(|line| line.windows(needle.len()).any(|part| part == needle))
        })
        .count()
}

async fn get(client: &reqwest::Client, app: &TestApp, query: &str) -> reqwest::Response {
    let url = app.url(&format!("/api/tracks/1/stream?{query}"));
    client.get(url).send().await.unwrap()
}

fn header(response: &reqwest::Response, name: reqwest::header::HeaderName) -> &str {
    response.headers()[name].to_str().unwrap()
}

#[tokio::test]
async fn ffmpeg_ends_within_a_second_of_the_client() {
    let app = TestApp::start().await;
    let file = library(&app).await;
    let (_, client) = app.user("anna", "listener").await;
    let mut stream = get(&client, &app, "quality=320").await;
    assert_eq!(stream.status(), 200);
    assert_eq!(header(&stream, CONTENT_TYPE), "audio/mpeg");
    assert_eq!(header(&stream, ACCEPT_RANGES), "none");
    assert!(stream.chunk().await.unwrap().is_some());
    assert_eq!(ffmpeg_on(&file), 1, "ffmpeg sends the track");

    drop(stream);
    drop(client);
    let left = Instant::now();
    while ffmpeg_on(&file) > 0 {
        assert!(
            left.elapsed() < Duration::from_secs(1),
            "ffmpeg outlives the client"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    app.stop().await;
}

#[tokio::test]
async fn beyond_the_limit_the_answer_is_503_with_retry_after() {
    // The harness gives the app one slot.
    let app = TestApp::start().await;
    let file = library(&app).await;
    let (_, client) = app.user("bruno", "listener").await;
    // MP3 320 of 540 s is too big for the buffers: ffmpeg keeps running, and its slot taken. Opus
    // of a silence this long can end before the next request and free the slot.
    let first = get(&client, &app, "quality=320").await;
    assert_eq!(first.status(), 200);
    assert_eq!(header(&first, CONTENT_TYPE), "audio/mpeg");

    // A HEAD tells what plays without a slot: no second ffmpeg, no wait.
    let url = app.url("/api/tracks/1/stream?quality=128&opus=webm");
    let started = Instant::now();
    let head = client.head(url).send().await.unwrap();
    assert_eq!(head.status(), 200);
    assert_eq!(
        header(&head, "x-melodico-stream".parse().unwrap()),
        "opus_128"
    );
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "HEAD waits for a slot"
    );
    assert_eq!(ffmpeg_on(&file), 1, "HEAD starts no ffmpeg");

    let refused = get(&client, &app, "quality=128&opus=webm").await;
    assert_eq!(refused.status(), 503);
    assert_eq!(header(&refused, RETRY_AFTER), "5");
    let error: Value = refused.json().await.unwrap();
    assert_eq!(error["error"]["code"], "transcode_busy");

    drop(first);
    let again = get(&client, &app, "quality=128&opus=webm").await;
    assert_eq!(
        again.status(),
        200,
        "the slot of the client that left is free"
    );
    assert_eq!(header(&again, CONTENT_TYPE), "audio/webm");
    drop(again);

    let original = get(&client, &app, "quality=original").await;
    assert_eq!(header(&original, CONTENT_TYPE), "audio/flac");
    let unknown = get(&client, &app, "quality=256").await;
    assert_eq!(unknown.status(), 400);
    app.stop().await;
}

#[tokio::test]
async fn without_ffmpeg_the_original_file_plays() {
    let app = TestApp::start_without_transcoding().await;
    let file = library(&app).await;
    let (_, client) = app.user("carla", "listener").await;
    let stream = get(&client, &app, "quality=128&opus=ogg").await;
    assert_eq!(stream.status(), 200);
    assert_eq!(header(&stream, CONTENT_TYPE), "audio/flac");
    assert_eq!(stream.bytes().await.unwrap(), std::fs::read(file).unwrap());
    let info: Value = app.get("/api/server/info").await.json().await.unwrap();
    assert_eq!(info["transcoding"], false);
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
async fn an_offset_of_60_s_starts_at_the_marker() {
    let app = TestApp::start().await;
    library(&app).await;
    let (_, client) = app.user("dario", "listener").await;
    let mut stream = get(&client, &app, "quality=128&offset=60").await;
    assert_eq!(stream.status(), 200);
    assert_eq!(
        header(&stream, "x-melodico-duration".parse().unwrap()),
        "540.000"
    );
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

    for offset in ["-1", "NaN", "inf"] {
        let refused = get(&client, &app, &format!("quality=320&offset={offset}")).await;
        assert_eq!(refused.status(), 422, "{offset}");
    }
    for query in ["quality=320&offset=abc", "offset=abc"] {
        let refused = get(&client, &app, query).await;
        assert_eq!(refused.status(), 400, "{query}");
        let error: Value = refused.json().await.unwrap();
        assert_eq!(error["error"]["code"], "bad_request");
    }
    app.stop().await;
}

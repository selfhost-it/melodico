//! Transcoded streams of a track: the profile the client asks for, the slots, the end of
//! ffmpeg with the client, and the offset.

mod common;
#[path = "common/marker.rs"]
mod marker;

use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};

use common::{Launch, TestApp};
use reqwest::header::{ACCEPT_RANGES, CONTENT_TYPE, RETRY_AFTER};
use serde_json::Value;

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
    let file = marker::library(&app).await;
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
    let file = marker::library(&app).await;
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
async fn each_listener_and_the_server_have_their_limit_and_a_slot_left_serves_the_next() {
    // Four slots, two of them for one listener at most.
    let app = TestApp::launch(Launch {
        slots: 4,
        ..Launch::default()
    })
    .await;
    marker::library(&app).await;
    let (_, anna) = app.user("anna", "listener").await;
    let (_, bruno) = app.user("bruno", "listener").await;
    let (_, carla) = app.user("carla", "listener").await;
    let start = async |client| {
        let stream = get(client, &app, "quality=320").await;
        assert_eq!(stream.status(), 200);
        stream
    };
    let refused = async |client| {
        let answer = get(client, &app, "quality=320").await;
        assert_eq!(answer.status(), 503);
        assert_eq!(header(&answer, RETRY_AFTER), "5");
    };
    let annas = [start(&anna).await, start(&anna).await];
    refused(&anna).await;
    let brunos = [start(&bruno).await, start(&bruno).await];
    refused(&carla).await;

    drop(annas);
    // The last 40 s, to the end: 640 kB at 128 kbit/s.
    let last = get(&carla, &app, "quality=128&offset=500").await;
    assert_eq!(last.status(), 200);
    assert!(last.bytes().await.unwrap().len() >= 640_000);
    drop(brunos);
    app.stop().await;
}

#[tokio::test]
async fn without_ffmpeg_the_original_file_plays() {
    let app = TestApp::start_without_transcoding().await;
    let file = marker::library(&app).await;
    let (_, client) = app.user("carla", "listener").await;
    let stream = get(&client, &app, "quality=128&opus=ogg").await;
    assert_eq!(stream.status(), 200);
    assert_eq!(header(&stream, CONTENT_TYPE), "audio/flac");
    assert_eq!(stream.bytes().await.unwrap(), std::fs::read(file).unwrap());
    let info: Value = app.get("/api/server/info").await.json().await.unwrap();
    assert_eq!(info["transcoding"], false);
    app.stop().await;
}

#[tokio::test]
async fn an_offset_of_60_s_starts_at_the_marker() {
    let app = TestApp::start().await;
    marker::library(&app).await;
    let (_, client) = app.user("dario", "listener").await;
    let stream = get(&client, &app, "quality=128&offset=60").await;
    assert_eq!(stream.status(), 200);
    assert_eq!(
        header(&stream, "x-melodico-duration".parse().unwrap()),
        "540.000"
    );
    marker::assert_at_start(&app, stream).await;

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

//! `stream`, `download` and `hls.m3u8` on `/rest`: the quality policy from `maxBitRate`,
//! `format` and `timeOffset` within the user's maximum quality, the estimated length, the
//! downloads and who may make them.

mod common;
#[path = "common/marker.rs"]
mod marker;

use std::time::{Duration, Instant};

use common::TestApp;
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpSocket;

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
    marker::library(&app).await;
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

#[tokio::test]
async fn time_offset_starts_a_transcode_at_the_marker() {
    let app = TestApp::start().await;
    marker::library(&app).await;
    let (_, params) = app_of(&app, "dario", "user", "128").await;
    let query = format!("{params}&id=tr-1&format=mp3&timeOffset=60");
    let stream = get(&app, "stream", &query).await;
    assert_eq!(stream.headers()["x-melodico-stream"], "mp3_128");
    marker::assert_at_start(&app, stream).await;

    for offset in ["-1", "abc"] {
        let query = format!("f=json&{params}&id=tr-1&timeOffset={offset}");
        assert_eq!(plays(&app, &query).await, "error 0", "{offset}");
    }
    app.stop().await;
}

#[tokio::test]
async fn the_last_second_arrives_whole_with_and_without_an_estimated_length() {
    let app = TestApp::start().await;
    let file = marker::library(&app).await;
    sqlx::query("UPDATE tracks SET duration_ms = 30000 WHERE id = 1")
        .execute(app.db.write())
        .await
        .unwrap();
    let (_, params) = app_of(&app, "lia", "user", "original").await;
    let params = format!("{params}&id=tr-1&timeOffset=10");
    for (rate, format, sent) in [
        (44_100, "format=mp3", "mp3_320"),
        (48_000, "format=mp3", "mp3_320"),
        (44_100, "format=mp3&maxBitRate=128", "mp3_128"),
        (44_100, "format=opus", "opus_128"),
        // At these rates LAME has at most 160 kbit/s, and 64 at the last one.
        (24_000, "format=mp3", "mp3_320"),
        (22_050, "format=mp3", "mp3_320"),
        (11_025, "format=mp3&maxBitRate=128", "mp3_128"),
    ] {
        // On a pure tone Opus goes a quarter above its bit rate. The last second comes after a silence.
        marker::tone(&file, "not(between(t,28.8,29))", 30, rate);
        for estimate in [true, false] {
            let query = format!("{params}&{format}&estimateContentLength={estimate}");
            let stream = get(&app, "stream", &query).await;
            assert_eq!(stream.headers()["x-melodico-stream"], sent);
            let length = stream.headers().contains_key(CONTENT_LENGTH);
            assert_eq!(length, estimate && sent != "opus_128", "{query}");
            let audio = stream.bytes().await.unwrap();
            let (start, long) = marker::last_sound(&app, &audio);
            assert!(
                (18_900..19_100).contains(&start) && (1000..1100).contains(&long),
                "{sent} of {rate} Hz, estimate {estimate}: {long} ms of sound from {start} ms"
            );
            // An app takes the duration from the length: no more zeros than the half second added.
            let zeros = audio.iter().rev().take_while(|byte| **byte == 0).count();
            assert!(zeros <= 20_000, "{sent} of {rate} Hz: {zeros} zeros");
        }
    }
    app.stop().await;
}

#[tokio::test]
async fn an_estimated_length_is_the_length_sent() {
    let app = TestApp::start().await;
    marker::library(&app).await;
    let (_, params) = app_of(&app, "elena", "user", "128").await;
    // 40 s left and half a second more at 128 kbit/s: 648 000 bytes.
    let query = format!("{params}&id=tr-1&timeOffset=500&estimateContentLength=true");
    let stream = get(&app, "stream", &query).await;
    assert_eq!(stream.headers()[CONTENT_LENGTH], "648000");
    assert_eq!(stream.bytes().await.unwrap().len(), 648_000);
    let without = get(&app, "stream", &format!("{params}&id=tr-1")).await;
    assert!(without.headers().get(CONTENT_LENGTH).is_none());
    app.stop().await;
}

/// An app that keeps little of the track ahead reads as it plays, 16 kB a second. The socket of the
/// server takes more only once a third of its buffer is free: over 30 s of this track.
#[tokio::test]
async fn an_app_that_reads_as_it_plays_gets_the_whole_track() {
    let app = TestApp::start().await;
    marker::library(&app).await;
    let (_, params) = app_of(&app, "ivo", "user", "128").await;
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(64 << 10).unwrap();
    let address = app.base.strip_prefix("http://").unwrap().parse().unwrap();
    let mut stream = socket.connect(address).await.unwrap();
    // HTTP/1.0: the audio comes as it is, until the end of the connection.
    let request = format!("GET /rest/stream?{params}&id=tr-1 HTTP/1.0\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();

    let start = tokio::time::Instant::now();
    let (mut buffer, mut taken) = ([0; 4096], 0);
    loop {
        let read = stream.read(&mut buffer).await.unwrap();
        if read == 0 {
            break;
        }
        taken += read as u64;
        if start.elapsed() < Duration::from_secs(40) {
            tokio::time::sleep_until(start + Duration::from_millis(taken / 16)).await;
        }
    }
    assert!(taken >= 540 * 16_000, "{taken} bytes");
    app.stop().await;
}

#[tokio::test]
async fn a_head_of_a_stream_takes_no_slot() {
    // One slot, held by a stream that nobody reads.
    let app = TestApp::start().await;
    marker::library(&app).await;
    let (_, params) = app_of(&app, "gino", "user", "320").await;
    let playing = get(&app, "stream", &format!("{params}&id=tr-1")).await;
    assert_eq!(playing.headers()["x-melodico-stream"], "mp3_320");

    let transcoder = app.state.transcoder.as_ref().unwrap();
    let estimate = "estimateContentLength=true";
    for (method, query, kind, length) in [
        (
            "stream",
            format!("maxBitRate=128&{estimate}"),
            "mp3_128",
            Some("8648000"),
        ),
        // No length, as the GET: 0 would be an empty file.
        ("stream.view", "maxBitRate=128".into(), "mp3_128", None),
        (
            "stream",
            format!("format=opus&{estimate}"),
            "opus_128",
            None,
        ),
    ] {
        let url = app.url(&format!("/rest/{method}?{params}&id=tr-1&{query}"));
        let started = Instant::now();
        let head = app.client.head(url).send().await.unwrap();
        assert!(started.elapsed() < Duration::from_secs(1), "no wait");
        assert_eq!(head.status(), 200);
        assert_eq!(head.headers()["x-melodico-stream"], kind);
        let sent = head.headers().get(CONTENT_LENGTH);
        assert_eq!(sent.map(|sent| sent.to_str().unwrap()), length, "{query}");
        assert_eq!(
            transcoder.usage().0,
            0,
            "the slot is still that of the stream"
        );
    }
    drop(playing);
    app.stop().await;
}

#[tokio::test]
async fn downloads_need_the_library_and_the_permission() {
    let app = TestApp::start().await;
    let file = marker::library(&app).await;
    let (id, params) = app_of(&app, "franco", "user", "128").await;
    let original = std::fs::read(file).unwrap();
    let track = get(&app, "download.view", &format!("{params}&id=tr-1")).await;
    assert_eq!(track.status(), 200);
    assert_eq!(
        track.headers()[CONTENT_TYPE],
        "audio/flac",
        "the original file"
    );
    let disposition = track.headers()[CONTENT_DISPOSITION].to_str().unwrap();
    assert!(disposition.starts_with("attachment"), "{disposition}");
    assert_eq!(track.bytes().await.unwrap(), original);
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

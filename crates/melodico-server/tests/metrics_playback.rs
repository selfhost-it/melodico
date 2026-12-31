//! One isolated registry shared by real REST and Subsonic playback paths.
mod common;
#[path = "common/marker.rs"]
mod marker;

use common::TestApp;
use melodico_core::metrics::metrics;
use reqwest::header::{ETAG, IF_NONE_MATCH, IF_RANGE, RANGE};

#[tokio::test]
async fn file_selection_and_final_bytes_are_independent_of_http_success() {
    let app = TestApp::launch(common::Launch {
        audiobooks: true,
        ..Default::default()
    })
    .await;
    let path = marker::library_and_book(&app).await;
    let size = path.metadata().unwrap().len();
    let (_, client) = app.user("listener", "user").await;
    let (_, key) = app.app_key(&client).await;
    let url = app.url("/api/tracks/1/stream");
    let head = client.head(&url).send().await.unwrap();
    let etag = &head.headers()[ETAG];
    assert!(
        !metrics()
            .render(&app.db)
            .contains("melodico_audio_streams_started_total")
    );
    let cached = client
        .get(&url)
        .header(IF_NONE_MATCH, etag)
        .send()
        .await
        .unwrap();
    assert_eq!(cached.status(), 304);
    let invalid = client
        .get(&url)
        .header(RANGE, format!("bytes={size}-"))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), 416);
    assert!(
        !metrics()
            .render(&app.db)
            .contains("melodico_audio_streams_started_total")
    );

    let whole = client.get(&url).send().await.unwrap();
    assert_eq!(whole.status(), 200);
    assert_eq!(whole.bytes().await.unwrap().len() as u64, size);
    let part = client
        .get(&url)
        .header(RANGE, "bytes=8-23")
        .header(IF_RANGE, etag)
        .send()
        .await
        .unwrap();
    assert_eq!(part.status(), 206);
    assert_eq!(part.bytes().await.unwrap().len(), 16);
    let ignored = client
        .get(&url)
        .header(RANGE, "bytes=1-7")
        .header(IF_RANGE, "\"old\"")
        .send()
        .await
        .unwrap();
    assert_eq!(ignored.status(), 200);
    assert_eq!(ignored.bytes().await.unwrap().len() as u64, size);

    let book = client
        .get(app.url("/api/audiobooks/1/files/1/stream"))
        .header(RANGE, "bytes=0-31")
        .send()
        .await
        .unwrap();
    assert_eq!(book.status(), 206);
    assert_eq!(book.bytes().await.unwrap().len(), 32);

    let params = format!(
        "v=1.16.1&c=test&apiKey={key}&id=tr-1&format=mp3&maxBitRate=128&timeOffset=500&estimateContentLength=true"
    );
    let transcode = app.get(&format!("/rest/stream.view?{params}")).await;
    assert_eq!(transcode.headers()["x-melodico-stream"], "mp3_128");
    assert_eq!(transcode.bytes().await.unwrap().len(), 648_000);
    form_post(&app, &key).await;
    let text = metrics().render(&app.db);
    let labels = r#"medium="music",api="rest",mode="original""#;
    for result in [
        "full",
        "partial",
        "ignored",
        "not_modified",
        "unsatisfiable",
    ] {
        let series = format!(
            r#"melodico_audio_range_requests_total{{medium="music",api="rest",result="{result}"}} 1"#
        );
        assert!(text.lines().any(|line| line == series), "{series}");
    }
    for series in [
        format!("melodico_audio_bytes_total{{{labels}}} {}", size*2+16),
        format!("melodico_audio_streams_started_total{{{labels}}} 3"),
        format!("melodico_audio_streams_active{{{labels}}} 0"),
        format!(r#"melodico_audio_streams_ended_total{{{labels},result="complete"}} 3"#),
        r#"melodico_audio_bytes_total{medium="audiobook",api="rest",mode="original"} 32"#.into(),
        r#"melodico_audio_range_requests_total{medium="music",api="subsonic",result="offset"} 1"#.into(),
        r#"melodico_audio_bytes_total{medium="music",api="subsonic",mode="transcode"} 648000"#.into(),
        r#"melodico_audio_streams_ended_total{medium="music",api="subsonic",mode="transcode",result="complete"} 1"#.into(),
    ] {
        assert!(text.lines().any(|line| line == series), "{series}");
    }
    app.stop().await;
}

async fn form_post(app: &TestApp, key: &str) {
    let part = reqwest::Client::new()
        .post(app.url("/rest/stream.view"))
        .header("content-type", "application/x-www-form-urlencoded")
        .header(RANGE, "bytes=0-6")
        .body(format!("v=1.16.1&c=test&apiKey={key}&id=tr-1&format=raw"))
        .send()
        .await
        .unwrap();
    assert_eq!(part.status(), 206);
    assert_eq!(part.bytes().await.unwrap().len(), 7);
    let text = metrics().render(&app.db);
    for expected in [
        r#"melodico_audio_range_requests_total{medium="music",api="subsonic",result="partial"} 1"#,
        r#"melodico_audio_bytes_total{medium="music",api="subsonic",mode="original"} 7"#,
    ] {
        assert!(text.lines().any(|line| line == expected), "{expected}");
    }
}

#[tokio::test]
async fn probing_an_unavailable_encoder_is_not_an_admission_attempt() {
    let app = TestApp::start_without_transcoding().await;
    common::library::load(&app.db).await;
    common::library::write_files(&app.music_dir());
    let (_, client) = app.user("capped", "listener").await;
    sqlx::query("UPDATE users SET max_quality='128'")
        .execute(app.db.write())
        .await
        .unwrap();
    let url = app.url("/api/tracks/1/stream");
    let prefix = r#"melodico_transcode_admissions_total{result="unavailable"}"#;
    assert_eq!(client.head(&url).send().await.unwrap().status(), 503);
    assert!(!metrics().render(&app.db).contains(prefix));
    assert_eq!(client.get(&url).send().await.unwrap().status(), 503);
    assert!(
        metrics()
            .render(&app.db)
            .lines()
            .any(|s| s == format!("{prefix} 1"))
    );
    app.stop().await;
}

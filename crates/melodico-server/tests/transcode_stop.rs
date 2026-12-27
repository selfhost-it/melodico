//! A server that stops during transcodes: each client gets an error, not the end of the audio, and no
//! ffmpeg outlives the server, not even with a client that reads nothing.

mod common;
#[path = "common/marker.rs"]
mod marker;
mod serve;

use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Launch, TestApp};
use reqwest::{Response, StatusCode};
use serde_json::json;
use serve::Server;

const PASSWORD: &str = "correct horse battery";

/// The rest of `stream`: whether it ends well.
async fn ends_well(mut stream: Response) -> bool {
    loop {
        match stream.chunk().await {
            Ok(Some(_)) => {}
            end => return end.is_ok(),
        }
    }
}

#[tokio::test]
async fn a_stop_fails_every_transcode_and_frees_its_slot() {
    let app = TestApp::launch(Launch {
        slots: 4,
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    marker::library_and_book(&app).await;
    let (_, anna) = app.user("anna", "user").await;
    let (_, bruno) = app.user("bruno", "user").await;
    let (_, key) = app.app_key(&bruno).await;
    let rest = format!("/rest/stream?v=1.16.1&c=Symfonium&apiKey={key}&id=tr-1");
    let paths = [
        "/api/tracks/1/stream?quality=320".to_owned(),
        "/api/audiobooks/1/files/1/stream?quality=320".to_owned(),
        format!("{rest}&format=mp3"),
        format!("{rest}&format=mp3&estimateContentLength=true"),
    ];
    let mut streams = Vec::new();
    for path in &paths {
        let mut stream = anna.get(app.url(path)).send().await.unwrap();
        assert_eq!(stream.headers()["x-melodico-stream"], "mp3_320");
        assert!(stream.chunk().await.unwrap().is_some());
        streams.push(stream);
    }
    let transcoder = app.state.transcoder.clone().unwrap();
    assert_eq!(transcoder.usage(), (0, 2), "every slot is taken");

    app.state.stopping.cancel();
    for (path, stream) in paths.iter().zip(streams) {
        assert!(!ends_well(stream).await, "{path} ends as the audio does");
    }
    // Each user keeps an entry in the map of the slots, but no slot.
    let stopped = Instant::now();
    loop {
        let ffmpegs = std::fs::read_to_string("/proc/thread-self/children").unwrap();
        let usage = transcoder.usage();
        if ffmpegs.is_empty() && usage == (4, 2) {
            break;
        }
        assert!(
            stopped.elapsed() < Duration::from_secs(5),
            "ffmpeg {ffmpegs:?}, free slots and users {usage:?}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    app.stop().await;
}

/// What each ffmpeg that reads `file` has read and written so far; a zombie has no command line.
fn ffmpegs_on(file: &str) -> Vec<String> {
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(|process| Some(process.ok()?.path()))
        .filter(|process| {
            std::fs::read(process.join("cmdline"))
                .is_ok_and(|line| String::from_utf8_lossy(&line).contains(file))
        })
        .filter_map(|process| std::fs::read_to_string(process.join("io")).ok())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn no_ffmpeg_outlives_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    let (data, music, password) = (path("data"), path("music"), path("password"));
    let track = path("music/Long.flac");
    std::fs::create_dir(&music).unwrap();
    std::fs::write(&password, PASSWORD).unwrap();
    let tone = "sine=frequency=440:duration=540";
    let made = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i", tone, &track])
        .status();
    assert!(made.unwrap().success());
    let env = [
        ("MELODICO_DATA_DIR", data.as_str()),
        ("MELODICO_MUSIC_DIR", &music),
        ("MELODICO_INITIAL_ADMIN__USERNAME", "admin"),
        ("MELODICO_INITIAL_ADMIN__PASSWORD_FILE", &password),
        ("MELODICO_TRANSCODE__MAX_CONCURRENT", "2"),
        // Nothing leaves the machine.
        ("MELODICO_JOBS__SCHEDULED", "false"),
        (
            "MELODICO_RADIO_BROWSER__SERVERS",
            r#"["http://127.0.0.1:9/"]"#,
        ),
        ("MELODICO_DEEZER__API_URL", "http://127.0.0.1:9/"),
    ];

    // Stopped while a client reads nothing, then started again and stopped without such a client.
    for stalled in [true, false] {
        let mut server = Server::start(&env);
        let base = format!("http://{}", server.listen);
        let client = common::client(Arc::default());
        let signed_in = client
            .post(format!("{base}/api/auth/login"))
            .header("sec-fetch-site", "same-origin")
            .json(&json!({ "username": "admin", "password": PASSWORD }))
            .send()
            .await
            .unwrap();
        assert!(signed_in.status().is_success());
        let start = Instant::now();
        let play = async || loop {
            let url = format!("{base}/api/tracks/1/stream?quality=320");
            let stream = client.get(url).send().await.unwrap();
            if stream.status() == StatusCode::OK {
                return stream;
            }
            // The first scan is not over.
            assert!(start.elapsed() < Duration::from_secs(20), "no track");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let mut unread = None;
        if stalled {
            unread = Some(play().await);
            // Until ffmpeg waits: the buffers on the way to the client are full.
            let mut last = Vec::new();
            loop {
                let now = ffmpegs_on(&track);
                if now == last {
                    break;
                }
                last = now;
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
        let mut playing = play().await;
        assert!(playing.chunk().await.unwrap().is_some());
        let streams = 1 + usize::from(stalled);
        assert_eq!(ffmpegs_on(&track).len(), streams);

        // `stop` checks that it exits within 10 s.
        let exit = tokio::task::spawn_blocking(move || server.stop());
        assert!(!ends_well(playing).await, "the track ends as if whole");
        assert!(exit.await.unwrap().success());
        let stopped = Instant::now();
        while !ffmpegs_on(&track).is_empty() {
            assert!(stopped.elapsed() < Duration::from_secs(1), "ffmpeg is left");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        if let Some(unread) = unread {
            assert!(!ends_well(unread).await, "the track ends as if whole");
        }
    }
}

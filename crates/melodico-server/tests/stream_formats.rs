//! The type of the stream of each format of synthlib: the scan reads the files, the stream
//! sends them as they are.

mod common;

use common::TestApp;
use reqwest::header::CONTENT_TYPE;
use synthlib::format::{FORMATS, Tone, encode};

fn content_type(format: &str) -> &'static str {
    match format {
        "flac-16-44" | "flac-24-96" => "audio/flac",
        "alac" | "aac" => "audio/mp4",
        "mp3-cbr-320" | "mp3-vbr" => "audio/mpeg",
        "opus" | "vorbis" => "audio/ogg",
        "wav" => "audio/wav",
        "aiff" => "audio/aiff",
        "wavpack" => "audio/x-wavpack",
        "ape" => "audio/x-ape",
        other => panic!("{other}: unknown format"),
    }
}

#[tokio::test]
async fn each_format_streams_with_its_type() {
    let app = TestApp::start().await;
    let album = app.music_dir().join("Synth/Formats");
    std::fs::create_dir_all(&album).unwrap();
    for (i, format) in FORMATS.iter().enumerate() {
        let tone = Tone {
            frequency: 220 + 20 * u32::try_from(i).unwrap(),
            seconds: 1,
        };
        encode(
            format,
            tone,
            &album.join(format!("{}.{}", format.name, format.ext)),
        )
        .unwrap();
    }
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    let (_, client) = app.user("carla", "listener").await;
    for format in FORMATS {
        let path = format!("Synth/Formats/{}.{}", format.name, format.ext);
        let id: i64 = sqlx::query_scalar("SELECT id FROM tracks WHERE path = ?")
            .bind(&path)
            .fetch_one(app.db.read())
            .await
            .unwrap();
        let stream = client
            .get(app.url(&format!("/api/tracks/{id}/stream")))
            .send()
            .await
            .unwrap();
        assert_eq!(stream.status(), 200, "{path}");
        let kind = stream.headers()[CONTENT_TYPE].to_str().unwrap().to_owned();
        assert_eq!(kind, content_type(format.name), "{path}");
        let file = std::fs::read(app.music_dir().join(&path)).unwrap();
        assert_eq!(stream.bytes().await.unwrap(), file, "{path}");
    }
    app.stop().await;
}

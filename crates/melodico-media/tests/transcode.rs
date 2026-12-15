//! Every format of synthlib to every profile, checked with ffprobe.

use std::num::NonZeroUsize;
use std::process::Command;

use futures_util::StreamExt;
use melodico_media::transcode::{Container, Profile, Transcoder};
use synthlib::format::{FORMATS, Tone, encode};

/// What ffprobe says of `file`: `key=value` lines of its streams and container.
fn probe(file: &std::path::Path) -> String {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries"])
        .arg("stream=codec_type,codec_name:format=format_name,nb_streams")
        .args(["-of", "default=nw=1"])
        .arg(file)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[tokio::test]
async fn every_format_transcodes_to_every_profile() {
    let dir = tempfile::tempdir().unwrap();
    let transcoder = Transcoder::detect("ffmpeg".as_ref(), "ffprobe".as_ref(), NonZeroUsize::MIN)
        .await
        .unwrap();
    let profiles = [
        (Profile::Mp3_320, "mp3", "mp3"),
        (Profile::Mp3_128, "mp3", "mp3"),
        (Profile::Opus128(Container::Ogg), "opus", "ogg"),
        (Profile::Opus128(Container::Webm), "opus", "matroska,webm"),
    ];
    for format in FORMATS {
        let source = dir.path().join(format!("{}.{}", format.name, format.ext));
        let tone = Tone {
            frequency: 440,
            seconds: 1,
        };
        encode(format, tone, &source).unwrap();
        for (profile, codec, container) in profiles {
            let chunks = transcoder.start(1, &source, profile, 0.0).await.unwrap();
            let bytes: Vec<_> = chunks.map(Result::unwrap).collect().await;
            let output = dir.path().join("output");
            std::fs::write(&output, bytes.concat()).unwrap();
            let probed = probe(&output);
            let what = format!("{} to {profile:?}: {probed}", format.name);
            let mut lines: Vec<&str> = probed.lines().collect();
            lines.sort_unstable();
            let codec = format!("codec_name={codec}");
            let container = format!("format_name={container}");
            let expected = [
                codec.as_str(),
                "codec_type=audio",
                &container,
                "nb_streams=1",
            ];
            assert_eq!(lines, expected, "{what}");
        }
    }
}

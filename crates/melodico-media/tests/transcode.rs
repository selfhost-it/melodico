//! Every format of synthlib to every profile, checked with ffprobe and the same at each run, and the
//! life of the ffmpeg process behind a stream.

use std::io;
use std::num::NonZeroUsize;
use std::path::Path;
use std::pin::Pin;
use std::process::Command;
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use melodico_media::transcode::{Container, Profile, Transcoder};
use synthlib::format::{FORMATS, Tone, by_name, encode};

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
            let run = async || {
                let chunks = transcoder.start(1, &source, profile, 0.0).await.unwrap();
                let bytes: Vec<_> = chunks.map(Result::unwrap).collect().await;
                bytes.concat()
            };
            let bytes = run().await;
            // After a cut Chromium asks again and joins the new stream to the bytes it has.
            let same = bytes == run().await;
            assert!(same, "{} to {profile:?} differs at each run", format.name);
            let output = dir.path().join("output");
            std::fs::write(&output, bytes).unwrap();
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

/// A transcode of `source` after its first chunk, and the pid of its ffmpeg: the only child of this
/// test, whose thread starts no other.
async fn started(
    transcoder: &Transcoder,
    source: &Path,
) -> (u32, Pin<Box<impl Stream<Item = io::Result<Bytes>>>>) {
    let chunks = transcoder.start(1, source, Profile::Mp3_320, 0.0).await;
    let mut chunks = Box::pin(chunks.unwrap());
    assert!(chunks.next().await.unwrap().is_ok());
    let children = std::fs::read_to_string("/proc/thread-self/children").unwrap();
    let pid = children.trim().parse().expect("one child");
    let line = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap();
    let line = String::from_utf8(line).unwrap();
    assert!(line.contains(source.to_str().unwrap()), "{line}");
    (pid, chunks)
}

/// Whether the process `pid` runs, or has ended and nobody has waited for it.
fn exists(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

#[tokio::test]
async fn ffmpeg_is_waited_for_after_its_end_a_failure_and_a_client_that_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("minute.flac");
    // 2.4 MB of MP3, more than the pipe and the chunks on their way hold: ffmpeg still runs after the
    // first chunk.
    let tone = Tone {
        frequency: 440,
        seconds: 60,
    };
    encode(by_name("flac-16-44").unwrap(), tone, &source).unwrap();
    // One slot: each transcode needs that of the one before.
    let transcoder = Transcoder::detect("ffmpeg".as_ref(), "ffprobe".as_ref(), NonZeroUsize::MIN)
        .await
        .unwrap();

    let (pid, chunks) = started(&transcoder, &source).await;
    let rest: Vec<_> = chunks.collect().await;
    assert!(rest.iter().all(Result::is_ok), "a whole track has no error");
    assert!(!exists(pid), "the stream ends before ffmpeg");

    let (pid, chunks) = started(&transcoder, &source).await;
    // As the system does when it runs out of memory.
    let killed = Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status();
    assert!(killed.unwrap().success());
    let mut rest: Vec<_> = chunks.collect().await;
    let error = rest.pop().unwrap().unwrap_err();
    assert!(error.to_string().starts_with("ffmpeg failed"), "{error}");
    assert!(rest.iter().all(Result::is_ok), "one error, the last item");
    assert!(!exists(pid), "the error comes before the end of ffmpeg");

    let (pid, chunks) = started(&transcoder, &source).await;
    drop(chunks);
    let left = Instant::now();
    while exists(pid) {
        assert!(left.elapsed() < Duration::from_secs(1), "ffmpeg stays");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

use std::num::NonZeroUsize;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::StreamExt;

use super::{Container, Profile, Refused, Transcoder, args};

/// A program in `dir` that runs `body` in sh, in place of ffmpeg.
fn fake(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("ffmpeg");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn transcoder(ffmpeg: &Path, wait: Duration, idle: Duration) -> Transcoder {
    Transcoder::new(ffmpeg, NonZeroUsize::MIN, wait, idle)
}

#[test]
fn each_profile_has_its_encoder_and_container() {
    let ogg = Profile::Opus128(Container::Ogg);
    let webm = Profile::Opus128(Container::Webm);
    let common =
        "-nostdin -hide_banner -loglevel error -i /m/a.flac -map 0:a:0 -vn -map_metadata -1";
    for (profile, name, kind, codec) in [
        (
            Profile::Mp3_320,
            "mp3_320",
            "audio/mpeg",
            "-c:a libmp3lame -b:a 320k -f mp3",
        ),
        (
            Profile::Mp3_128,
            "mp3_128",
            "audio/mpeg",
            "-c:a libmp3lame -b:a 128k -f mp3",
        ),
        (
            ogg,
            "opus_128",
            "audio/ogg",
            "-c:a libopus -b:a 128k -f ogg",
        ),
        (
            webm,
            "opus_128",
            "audio/webm",
            "-c:a libopus -b:a 128k -f webm",
        ),
    ] {
        assert_eq!(profile.name(), name);
        assert_eq!(profile.content_type(), kind);
        let line = line(&args(Path::new("/m/a.flac"), profile, 0.0));
        assert_eq!(line, format!("{common} {codec} pipe:1"));
    }
}

fn line(args: &[std::ffi::OsString]) -> String {
    let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
    args.join(" ")
}

#[test]
fn an_offset_seeks_in_the_input() {
    let file = Path::new("/m/a.flac");
    let seek = line(&args(file, Profile::Mp3_128, 61.25));
    assert!(
        seek.starts_with("-nostdin -hide_banner -loglevel error -ss 61.250 -i /m/a.flac -map"),
        "{seek}"
    );
}

#[tokio::test]
async fn the_output_comes_in_chunks_until_ffmpeg_ends() {
    let dir = tempfile::tempdir().unwrap();
    let ffmpeg = fake(dir.path(), "printf one; sleep 0.1; printf two");
    let transcoder = transcoder(&ffmpeg, Duration::from_secs(1), Duration::from_secs(5));
    let chunks = transcoder
        .start(1, Path::new("a.flac"), Profile::Mp3_320, 0.0)
        .await
        .unwrap();
    let chunks: Vec<_> = chunks.map(Result::unwrap).collect().await;
    assert_eq!(chunks.concat(), b"onetwo");
}

#[tokio::test]
async fn a_failed_ffmpeg_ends_the_stream_with_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let ffmpeg = fake(dir.path(), "printf some; echo 'Invalid data' >&2; exit 1");
    let transcoder = transcoder(&ffmpeg, Duration::from_secs(1), Duration::from_secs(5));
    let mut chunks = Box::pin(
        transcoder
            .start(1, Path::new("a.flac"), Profile::Mp3_128, 0.0)
            .await
            .unwrap(),
    );
    assert_eq!(&chunks.next().await.unwrap().unwrap()[..], b"some");
    let error = chunks.next().await.unwrap().unwrap_err();
    assert!(error.to_string().starts_with("ffmpeg failed"), "{error}");
    assert!(chunks.next().await.is_none());
}

#[tokio::test]
async fn an_ffmpeg_without_output_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let ffmpeg = fake(dir.path(), "exec sleep 30");
    let idle = Duration::from_millis(300);
    let transcoder = transcoder(&ffmpeg, Duration::from_secs(1), idle);
    let started = Instant::now();
    let mut chunks = Box::pin(
        transcoder
            .start(1, Path::new("a.flac"), Profile::Mp3_128, 0.0)
            .await
            .unwrap(),
    );
    let error = chunks.next().await.unwrap().unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(chunks.next().await.is_none());
}

#[tokio::test]
async fn a_client_that_takes_nothing_frees_its_slot() {
    let dir = tempfile::tempdir().unwrap();
    let ffmpeg = fake(dir.path(), "exec yes");
    // Wide for a loaded machine: `idle` also bounds the first output of the fake ffmpeg.
    let idle = Duration::from_secs(2);
    let transcoder = transcoder(&ffmpeg, Duration::from_secs(30), idle);
    let file = Path::new("a.flac");
    let stalled = transcoder
        .start(1, file, Profile::Mp3_320, 0.0)
        .await
        .unwrap();
    let started = Instant::now();
    assert!(
        transcoder
            .start(1, file, Profile::Mp3_320, 0.0)
            .await
            .is_ok()
    );
    assert!(started.elapsed() >= idle);
    let mut stalled = Box::pin(stalled);
    assert!(stalled.next().await.unwrap().is_ok());
    let error = stalled.next().await.unwrap().unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert_eq!(error.to_string(), "the client took no output");
    assert!(stalled.next().await.is_none());
}

#[tokio::test]
async fn beyond_the_slots_a_transcode_is_refused_until_one_ends() {
    let dir = tempfile::tempdir().unwrap();
    let ffmpeg = fake(dir.path(), "exec sleep 30");
    let wait = Duration::from_millis(200);
    let transcoder = transcoder(&ffmpeg, wait, Duration::from_secs(60));
    let file = Path::new("a.flac");
    let first = transcoder
        .start(1, file, Profile::Mp3_320, 0.0)
        .await
        .unwrap();
    let started = Instant::now();
    let refused = transcoder.start(1, file, Profile::Mp3_320, 0.0).await;
    assert!(matches!(refused, Err(Refused::Busy)));
    assert!(started.elapsed() >= wait);
    drop(first);
    assert!(
        transcoder
            .start(1, file, Profile::Mp3_320, 0.0)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_user_holds_half_of_the_slots_at_most() {
    let dir = tempfile::tempdir().unwrap();
    let ffmpeg = fake(dir.path(), "exec sleep 30");
    let wait = Duration::from_millis(300);
    let eight = NonZeroUsize::new(8).unwrap();
    let transcoder = Transcoder::new(&ffmpeg, eight, wait, Duration::from_secs(60));
    let file = Path::new("a.flac");
    let mut running = Vec::new();
    for _ in 0..4 {
        running.push(
            transcoder
                .start(1, file, Profile::Mp3_128, 0.0)
                .await
                .unwrap(),
        );
    }
    let refused = transcoder.start(1, file, Profile::Mp3_128, 0.0).await;
    assert!(matches!(refused, Err(Refused::Busy)));
    assert!(
        transcoder
            .start(2, file, Profile::Mp3_128, 0.0)
            .await
            .is_ok()
    );
    running.pop();
    assert!(
        transcoder
            .start(1, file, Profile::Mp3_128, 0.0)
            .await
            .is_ok()
    );
}

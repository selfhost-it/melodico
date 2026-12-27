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
    let common = "-nostdin -hide_banner -loglevel error -i /m/a.flac -map 0:a:0 -vn -map_metadata -1 -fflags +bitexact";
    for (profile, name, kind, codec) in [
        (
            Profile::Mp3_320,
            "mp3_320",
            "audio/mpeg",
            "-af aformat=sample_rates=44100|48000|32000 -c:a libmp3lame -b:a 320k -f mp3",
        ),
        (
            Profile::Mp3_128,
            "mp3_128",
            "audio/mpeg",
            "-af aformat=sample_rates=44100|48000|32000 -c:a libmp3lame -b:a 128k -f mp3",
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
    let wait = Duration::from_secs(30);
    let mut transcoder = transcoder(&ffmpeg, wait, Duration::from_secs(60));
    transcoder.stalled = Duration::from_secs(1);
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
    assert!(started.elapsed() >= transcoder.stalled);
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

#[tokio::test]
async fn a_failed_spawn_returns_both_slots() {
    let dir = tempfile::tempdir().unwrap();
    let ffmpeg = dir.path().join("ffmpeg");
    let transcoder = transcoder(&ffmpeg, Duration::from_secs(2), Duration::from_secs(5));
    let start = || transcoder.start(1, Path::new("track.flac"), Profile::Mp3_128, 0.0);
    for _ in 0..3 {
        assert!(matches!(start().await, Err(Refused::Spawn(_))));
        assert_eq!(transcoder.slots.available_permits(), 1);
        assert_eq!(transcoder.user_slots(1).available_permits(), 2);
    }
    fake(dir.path(), "printf done");
    let mut stream = Box::pin(start().await.unwrap());
    assert_eq!(&stream.next().await.unwrap().unwrap()[..], b"done");
    assert!(stream.next().await.is_none());
    assert_eq!(transcoder.slots.available_permits(), 1);
    assert_eq!(transcoder.user_slots(1).available_permits(), 2);
}

fn four_slots(ffmpeg: &Path) -> Transcoder {
    Transcoder::new(
        ffmpeg,
        NonZeroUsize::new(4).unwrap(),
        super::WAIT,
        super::IDLE,
    )
}

#[tokio::test]
async fn track_changes_and_waiters_keep_one_semaphore_per_user() {
    use std::sync::Arc;

    let dir = tempfile::tempdir().unwrap();
    let ffmpeg = fake(dir.path(), "exec sleep 30");
    let transcoder = four_slots(&ffmpeg);
    let play = |user, file| transcoder.start(user, file, Profile::Mp3_128, 0.0);
    let first = play(1, Path::new("a.flac")).await.unwrap();
    let second = play(1, Path::new("b.flac")).await.unwrap();
    let other = play(2, Path::new("x.flac")).await.unwrap();
    let last = play(2, Path::new("y.flac")).await.unwrap();

    let mut next = Box::pin(play(1, Path::new("c.flac")));
    let mut waiting = Box::pin(play(3, Path::new("z.flac")));
    // Poll once. User 1 waits for a personal slot, user 3 holds one and waits for a global slot.
    tokio::select! {
        biased;
        _ = &mut next => panic!("user limit exceeded"),
        _ = &mut waiting => panic!("global limit exceeded"),
        () = std::future::ready(()) => {}
    }
    // Weak observers must not keep an otherwise idle semaphore alive.
    let identity = |user| Arc::downgrade(&transcoder.user_slots(user));
    let original = [1, 2, 3].map(identity);
    for user in 4..2048 {
        drop(transcoder.user_slots(user));
    }
    for (before, after) in original.iter().zip([1, 2, 3].map(identity)) {
        assert!(before.ptr_eq(&after));
    }
    assert_eq!(transcoder.user_slots(3).available_permits(), 1);
    drop(last);
    let third = waiting.await.unwrap();
    assert_eq!(transcoder.user_slots(1).available_permits(), 0);
    drop(first);
    let replacement = next.await.unwrap();
    assert_eq!(transcoder.user_slots(1).available_permits(), 0);
    assert_eq!(transcoder.slots.available_permits(), 0);
    drop((second, other, third, replacement));
}

/// Run by itself in a fresh process. Only the four overlapping requests launch children.
/// Subsequent lookups simulate user history without paying for codec work.
#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "isolated transcode slot measurements"]
async fn profile_user_slots() {
    fn children() -> usize {
        std::fs::read_to_string("/proc/thread-self/children")
            .unwrap()
            .split_whitespace()
            .count()
    }

    fn snapshot(label: &str, transcoder: &Transcoder, expected: usize) {
        let field = |path, key| {
            let text = std::fs::read_to_string(path).unwrap();
            text.lines()
                .find_map(|line| line.strip_prefix(key))
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
                .parse::<usize>()
                .unwrap()
        };
        let rss = field("/proc/self/smaps_rollup", "Rss:");
        let peak = field("/proc/self/status", "VmHWM:");
        let entries = transcoder.users.lock().unwrap().len();
        let count = children();
        assert_eq!(count, expected);
        println!("{label} entries={entries} children={count} rss_kib={rss} hwm_kib={peak}");
    }

    let dir = tempfile::tempdir().unwrap();
    let ffmpeg = fake(dir.path(), "printf x; exec sleep 30");
    let transcoder = four_slots(&ffmpeg);
    snapshot("empty", &transcoder, 0);
    let mut streams = Vec::new();
    for user in 1..=4 {
        let stream = transcoder
            .start(user, Path::new("track.flac"), Profile::Mp3_128, 0.0)
            .await
            .unwrap();
        let mut stream = Box::pin(stream);
        assert_eq!(&stream.next().await.unwrap().unwrap()[..], b"x");
        streams.push(stream);
    }
    snapshot("active", &transcoder, 4);
    let mut previous = 4;
    for total in [10, 1_000, 100_000] {
        let start = Instant::now();
        for user in previous + 1..=total {
            drop(transcoder.user_slots(user));
        }
        let elapsed = start.elapsed().as_nanos();
        let added = u128::try_from(total - previous).unwrap();
        snapshot(&format!("users={total}"), &transcoder, 4);
        let start = Instant::now();
        for user in 0..100_000 {
            drop(transcoder.user_slots(user % 4 + 1));
        }
        let repeat = start.elapsed().as_nanos() / 100_000;
        println!("new_ns={} repeat_ns={repeat}", elapsed / added);
        previous = total;
    }
    let start = Instant::now();
    std::thread::scope(|scope| {
        for user in 1..=4 {
            let transcoder = &transcoder;
            scope.spawn(move || {
                for _ in 0..100_000 {
                    drop(transcoder.user_slots(user));
                }
            });
        }
    });
    println!("parallel_ns={}", start.elapsed().as_nanos() / 400_000);
    drop(streams);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(transcoder.slots.available_permits(), 4);
    snapshot("idle", &transcoder, 0);
}

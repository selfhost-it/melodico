use std::fs::{self, File, Permissions};
use std::num::NonZeroUsize;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use futures_util::StreamExt;

use crate::transcode::{Input, Profile, Transcoder};

fn fake(dir: &Path, body: &str) -> Transcoder {
    let path = dir.join("ffmpeg");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
    let wait = Duration::from_secs(2);
    Transcoder::new(&path, NonZeroUsize::MIN, wait, Duration::from_secs(30))
}

#[tokio::test]
async fn a_late_read_error_survives_a_full_log_for_tracks_and_books() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("audio.flac");
    fs::write(&file, b"readable again after the failure").unwrap();
    let transcoder = fake(
        dir.path(),
        r"printf audio
           printf '%09000d\n' 0 >&2
           echo 'Error during demuxing: Invalid data found when processing input' >&2
           echo 'Error during demuxing: Input/output error' >&2
           printf '%09000d\n' 0 >&2",
    );
    for input in [Input::Path(&file), Input::Open(File::open(&file).unwrap())] {
        let chunks = transcoder
            .start_input(1, input, Profile::Mp3_320, 0.0)
            .await
            .unwrap();
        let mut chunks = Box::pin(chunks);
        assert_eq!(&chunks.next().await.unwrap().unwrap()[..], b"audio");
        let error = chunks.next().await.expect("a read error").unwrap_err();
        assert!(error.to_string().contains("Input/output error"), "{error}");
        assert!(chunks.next().await.is_none());
    }
}

#[tokio::test]
async fn leaving_during_the_final_read_releases_the_slot() {
    use std::io::{Write, pipe};
    use std::os::fd::OwnedFd;

    let dir = tempfile::tempdir().unwrap();
    let transcoder = fake(dir.path(), "printf audio; echo 'damaged frame' >&2");
    let (reader, mut writer) = pipe().unwrap();
    let input = Input::Open(File::from(OwnedFd::from(reader)));
    let chunks = transcoder
        .start_input(1, input, Profile::Mp3_320, 0.0)
        .await
        .unwrap();
    let mut chunks = Box::pin(chunks);
    assert_eq!(&chunks.next().await.unwrap().unwrap()[..], b"audio");
    // The fake encoder ignores stdin. Only the final check can drain more than a pipeful.
    let writer = tokio::task::spawn_blocking(move || {
        writer.write_all(&vec![0; 2 << 20]).unwrap();
        writer
    })
    .await
    .unwrap();
    drop(chunks);
    let slot = tokio::time::timeout(Duration::from_secs(2), transcoder.slots.acquire()).await;
    drop(writer);
    assert!(slot.is_ok(), "final read still holds the slot");
}

#[tokio::test]
async fn a_delayed_reap_does_not_hold_the_timeout_response() {
    use std::io::{Error, ErrorKind};
    let (chunks, taken) = tokio::sync::mpsc::channel(1);
    drop(chunks);
    let (finished, receiver) = tokio::sync::oneshot::channel();
    let failure = Err(Error::from(ErrorKind::TimedOut));
    let mut pump = std::pin::pin!(super::notify_then_wait(
        finished,
        failure,
        std::future::pending()
    ));
    assert!(futures_util::poll!(&mut pump).is_pending());
    let item = tokio::time::timeout(Duration::from_secs(1), super::next(Some((taken, receiver))))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(item.0.unwrap_err().kind(), ErrorKind::TimedOut);
    assert!(item.1.is_none());
}

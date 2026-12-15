//! ffmpeg found at start: present, absent, and without libopus.

use std::num::NonZeroUsize;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use melodico_media::transcode::Transcoder;

const ONE: NonZeroUsize = NonZeroUsize::MIN;

/// A program in `dir` that answers `-version` and lists only the encoder libmp3lame.
fn without_libopus(dir: &Path) -> PathBuf {
    let path = dir.join("ffmpeg");
    let script = "#!/bin/sh
case \"$*\" in
  *-encoders*) echo ' A....D libmp3lame           libmp3lame MP3 (MPEG audio layer 3)' ;;
  *) echo 'ffmpeg version 0-fake' ;;
esac
";
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[tokio::test]
async fn ffmpeg_and_ffprobe_from_path() {
    let found = Transcoder::detect("ffmpeg".as_ref(), "ffprobe".as_ref(), ONE).await;
    assert!(found.is_ok(), "{found:?}");
}

#[tokio::test]
async fn a_missing_program_turns_transcoding_off() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("ffmpeg");
    let reason = Transcoder::detect(&missing, "ffprobe".as_ref(), ONE)
        .await
        .unwrap_err();
    assert!(reason.contains("ffmpeg -version"), "{reason}");
    let reason = Transcoder::detect("ffmpeg".as_ref(), &dir.path().join("ffprobe"), ONE)
        .await
        .unwrap_err();
    assert!(reason.contains("ffprobe -version"), "{reason}");
}

#[tokio::test]
async fn an_ffmpeg_without_libopus_turns_transcoding_off() {
    let dir = tempfile::tempdir().unwrap();
    let fake = without_libopus(dir.path());
    let reason = Transcoder::detect(&fake, "ffprobe".as_ref(), ONE)
        .await
        .unwrap_err();
    assert!(reason.ends_with("has no encoder libopus"), "{reason}");
}

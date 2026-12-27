//! How the stream of a file ends when its disk fails halfway, and when the file is damaged or cut short.

use std::fs::{self, File};
use std::io::Write;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use futures_util::StreamExt;
use melodico_media::transcode::{Container, Input, Profile, Transcoder};
use rustix::fs::{Mode, OFlags};
use rustix::pty::{OpenptFlags, openpt, ptsname, unlockpt};
use rustix::termios::{OptionalActions, tcgetattr, tcsetattr};
use synthlib::format::{Tone, by_name, encode};

const PROFILES: [Profile; 2] = [Profile::Mp3_320, Profile::Opus128(Container::Ogg)];

async fn transcoder() -> Transcoder {
    Transcoder::detect("ffmpeg".as_ref(), "ffprobe".as_ref(), NonZeroUsize::MIN)
        .await
        .unwrap()
}

/// The size of the stream of `input`, and the error that ends it, if any.
async fn stream(
    transcoder: &Transcoder,
    input: Input<'_>,
    profile: Profile,
) -> (usize, Option<String>) {
    let chunks = transcoder.start_input(1, input, profile, 0.0).await;
    let chunks: Vec<_> = chunks.unwrap().collect().await;
    let size = chunks.iter().flatten().map(Bytes::len).sum();
    let mut errors = chunks.into_iter().filter_map(Result::err);
    (size, errors.next().map(|e| e.to_string()))
}

fn make(dir: &Path, format: &str) -> (PathBuf, Vec<u8>) {
    let format = by_name(format).unwrap();
    let path = dir.join(format!("{}.{}", format.name, format.ext));
    let tone = Tone {
        frequency: 440,
        seconds: 10,
    };
    encode(format, tone, &path).unwrap();
    let bytes = fs::read(&path).unwrap();
    (path, bytes)
}

/// A file that gives `bytes`, then "Input/output error" at every read, as a broken disk does: a terminal
/// whose other side is closed.
fn failing_after(bytes: Vec<u8>) -> File {
    let file = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    unlockpt(&file).unwrap();
    let other = ptsname(&file, Vec::new()).unwrap();
    // Not for ffmpeg: the other side would stay open in it.
    let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
    let other = rustix::fs::open(other, flags, Mode::empty()).unwrap();
    let mut raw = tcgetattr(&other).unwrap();
    raw.make_raw();
    tcsetattr(&other, OptionalActions::Now, &raw).unwrap();
    std::thread::spawn(move || File::from(other).write_all(&bytes));
    File::from(file)
}

#[tokio::test]
async fn a_disk_that_fails_halfway_ends_the_stream_with_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let transcoder = transcoder().await;
    for format in ["flac-16-44", "mp3-cbr-320", "opus"] {
        let (path, mut bytes) = make(dir.path(), format);
        bytes.truncate(bytes.len() / 2);
        for profile in PROFILES {
            let (whole, error) = stream(&transcoder, Input::Path(&path), profile).await;
            assert_eq!(error, None, "{format}");
            let file = Input::Open(failing_after(bytes.clone()));
            let (size, error) = stream(&transcoder, file, profile).await;
            let error = error.unwrap_or_else(|| panic!("{format} to {profile:?}: a regular end"));
            assert!(error.contains("Input/output error"), "{format}: {error}");
            // What came before plays.
            assert!(
                size > whole / 3 && size < whole * 2 / 3,
                "{size} of {whole}"
            );
        }
    }
}

#[tokio::test]
async fn a_damaged_or_cut_file_plays_to_its_end() {
    let dir = tempfile::tempdir().unwrap();
    let transcoder = transcoder().await;
    let formats = [
        "flac-16-44",
        "mp3-cbr-320",
        "opus",
        "vorbis",
        "wav",
        "wavpack",
    ];
    for (format, profile) in formats.into_iter().zip(PROFILES.into_iter().cycle()) {
        let (path, mut bytes) = make(dir.path(), format);
        let (whole, _) = stream(&transcoder, Input::Path(&path), profile).await;
        let half = bytes.len() / 2;
        for byte in &mut bytes[half..half + 300] {
            *byte = !*byte;
        }
        for (kept, least) in [(bytes.len(), 80), (half, 40)] {
            fs::write(&path, &bytes[..kept]).unwrap();
            for input in [Input::Path(&path), Input::Open(File::open(&path).unwrap())] {
                let (size, error) = stream(&transcoder, input, profile).await;
                assert_eq!(error, None, "{format}, {kept} bytes");
                let part = format!("{format}, {kept} bytes: {size} of {whole}");
                assert!(size * 100 > whole * least, "{part}");
            }
        }
    }
}

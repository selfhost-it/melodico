//! A synthetic track and a seek check shared by the REST and Subsonic stream tests.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::common::TestApp;
use crate::common::library::{load, write_files};

const SAMPLE: &str = "from-60.mp3";

/// Load the library and replace track 1 with a 540 s FLAC, silent except for a 440 Hz tone
/// from 60 s to 61 s. Track 3 keeps its 320 kbit/s MP3 metadata.
pub async fn library(app: &TestApp) -> PathBuf {
    load(&app.db).await;
    write_files(&app.music_dir());
    let path = app
        .music_dir()
        .join("Miles Davis/Kind of Blue/01 So What.flac");
    let marker = "aevalsrc=exprs='if(between(t,60,61),0.5*sin(2*PI*440*t),0)':s=44100:d=540";
    let made = Command::new("ffmpeg")
        .args([
            "-v", "error", "-y", "-f", "lavfi", "-i", marker, "-c:a", "flac",
        ])
        .arg(&path)
        .output()
        .expect("run ffmpeg to generate the marker");
    assert!(
        made.status.success(),
        "ffmpeg failed to generate the marker: {}",
        String::from_utf8_lossy(&made.stderr)
    );
    path
}

/// After a seek to 60 s, the first silence should start one second into the stream.
pub async fn assert_at_start(app: &TestApp, mut stream: reqwest::Response) {
    // At least six seconds of MP3 at 128 kbit/s: the full marker, then silence.
    const BYTES: usize = 100_000;
    let mut start = Vec::with_capacity(BYTES);
    while start.len() < BYTES {
        let Some(chunk) = stream.chunk().await.expect("read transcoded MP3") else {
            panic!(
                "MP3 ended after {} bytes, expected at least {BYTES}",
                start.len()
            );
        };
        start.extend_from_slice(&chunk);
    }
    drop(stream);
    std::fs::write(app.data_dir().join(SAMPLE), start).expect("write the MP3 sample");
    let silence = first_silence(app.data_dir());
    assert!(
        (silence - 1.0).abs() <= 0.5,
        "the stream starts {}s off",
        1.0 - silence
    );
}

/// Measure the start of the first silence in seconds.
fn first_silence(dir: &Path) -> f64 {
    let graph = format!("amovie={SAMPLE},silencedetect=noise=-40dB:d=0.2");
    let out = Command::new("ffprobe")
        .current_dir(dir)
        .args(["-v", "error", "-f", "lavfi", "-i", &graph])
        .args([
            "-show_entries",
            "frame_tags=lavfi.silence_start",
            "-of",
            "csv=p=0",
        ])
        .output()
        .expect("run ffprobe on the MP3 sample");
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ffprobe failed: {errors}");
    let starts = String::from_utf8(out.stdout).expect("ffprobe output in UTF-8");
    let first = starts
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_else(|| panic!("ffprobe found no silence in the sample: {errors}"));
    first
        .parse()
        .unwrap_or_else(|error| panic!("invalid ffprobe silence time {first:?}: {error}"))
}

//! Every format comes back from ffprobe with the expected codec, sample rate, bit depth and duration.

use std::path::Path;
use std::process::Command;

use synthlib::catalog::Tags;
use synthlib::format::{FORMATS, Tone, encode};
use synthlib::tags;

/// ffprobe's view of a file: codec, sample rate, bits per sample (lossless only) and duration.
fn probe(path: &Path) -> (String, u32, Option<u32>, f64) {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "a:0", "-show_entries"])
        .arg("stream=codec_name,sample_rate,bits_per_raw_sample:format=duration")
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(path)
        .output()
        .expect("ffprobe in PATH");
    assert!(
        output.status.success(),
        "ffprobe {}: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .unwrap_or_else(|| panic!("no {key} for {}", path.display()))
            .to_owned()
    };
    (
        field("codec_name"),
        field("sample_rate").parse().unwrap(),
        field("bits_per_raw_sample").parse().ok(),
        field("duration").parse().unwrap(),
    )
}

fn expected_codec(name: &str) -> &str {
    match name {
        "flac-16-44" | "flac-24-96" => "flac",
        "mp3-cbr-320" | "mp3-vbr" => "mp3",
        "wav" => "pcm_s16le",
        "aiff" => "pcm_s16be",
        other => other,
    }
}

#[test]
fn every_format_is_read_back_by_ffprobe() {
    let dir = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for (i, format) in (0u32..).zip(FORMATS) {
        let tone = Tone {
            frequency: 220 + 55 * i,
            seconds: 1 + i % 10,
        };
        let path = dir.path().join(format!("{}.{}", format.name, format.ext));
        encode(format, tone, &path).unwrap();
        let (codec, sample_rate, bits, duration) = probe(&path);
        let bits_expected = match format.name {
            "flac-24-96" => Some(24),
            "flac-16-44" => Some(16),
            _ => bits,
        };
        if codec != expected_codec(format.name)
            || sample_rate != format.sample_rate
            || bits != bits_expected
            || (duration - f64::from(tone.seconds)).abs() > 0.05
        {
            failures.push(format!(
                "{}: {codec} {sample_rate} Hz {bits:?} bit {duration} s, expected {} {} Hz {bits_expected:?} bit {} s",
                format.name,
                expected_codec(format.name),
                format.sample_rate,
                tone.seconds
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        FORMATS.len(),
        "no temporary file left behind"
    );
}

#[test]
fn every_format_gives_the_same_bytes_twice() {
    let dir = tempfile::tempdir().unwrap();
    let tags = Tags {
        title: Some("Eco".into()),
        artist: Some("Lena Varo".into()),
        track: Some(1),
        ..Tags::default()
    };
    let tone = Tone {
        frequency: 440,
        seconds: 1,
    };
    let differ: Vec<_> = FORMATS
        .iter()
        .filter(|format| {
            let [a, b] = ["a", "b"].map(|run| {
                let path = dir
                    .path()
                    .join(format!("{run}-{}.{}", format.name, format.ext));
                encode(format, tone, &path).unwrap();
                tags::write(&path, &tags, None).unwrap();
                std::fs::read(path).unwrap()
            });
            a != b
        })
        .map(|format| format.name)
        .collect();
    assert!(differ.is_empty(), "different bytes for {differ:?}");
}

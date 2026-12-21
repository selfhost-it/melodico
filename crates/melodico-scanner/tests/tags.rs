//! Tags and audio properties of every format and of every scenario of the `edge` library:
//! durations within 100 ms.

use std::path::Path;

use melodico_scanner::tags::{self, Read};
use synthlib::catalog::{self, Tags as Written};
use synthlib::edge;
use synthlib::format::{FORMATS, Tone, encode};

/// A few bytes that pass for a JPEG: lofty does not decode pictures.
const COVER: [u8; 6] = [0xFF, 0xD8, 0xFF, 0xE0, 0xFF, 0xD9];

fn codec_of(format: &str) -> (&str, &str) {
    match format {
        "flac-16-44" | "flac-24-96" => ("flac", "flac"),
        "alac" => ("alac", "mp4"),
        "aac" => ("aac", "mp4"),
        "mp3-cbr-320" | "mp3-vbr" => ("mp3", "mp3"),
        "opus" => ("opus", "ogg"),
        "vorbis" => ("vorbis", "ogg"),
        "wav" => ("pcm", "wav"),
        "aiff" => ("pcm", "aiff"),
        "wavpack" => ("wavpack", "wv"),
        "ape" => ("ape", "ape"),
        other => panic!("{other}: unknown format"),
    }
}

/// What `read` must make of the tags synthlib wrote.
fn differences(read: &Read, written: &Written, seconds: u32) -> Vec<String> {
    let t = &read.tags;
    let one = |v: &Option<String>| v.iter().cloned().collect::<Vec<_>>();
    let artists = written
        .artists
        .clone()
        .unwrap_or_else(|| one(&written.artist));
    let checks = [
        (
            "title",
            format!("{:?}", t.title),
            format!("{:?}", written.title),
        ),
        (
            "artists",
            format!("{:?}", t.artists),
            format!("{artists:?}"),
        ),
        (
            "album artists",
            format!("{:?}", t.album_artists),
            format!("{:?}", one(&written.album_artist)),
        ),
        (
            "album",
            format!("{:?}", t.album),
            format!("{:?}", written.album),
        ),
        (
            "track",
            format!("{:?}", t.track),
            format!("{:?}", written.track),
        ),
        (
            "track total",
            format!("{:?}", t.track_total),
            format!("{:?}", written.track_total),
        ),
        (
            "disc",
            format!("{:?}", t.disc),
            format!("{:?}", written.disc),
        ),
        (
            "disc total",
            format!("{:?}", t.disc_total),
            format!("{:?}", written.disc_total),
        ),
        (
            "year",
            format!("{:?}", t.year),
            format!("{:?}", written.year.map(|y| i32::try_from(y).unwrap())),
        ),
        (
            "genres",
            format!("{:?}", t.genres),
            format!("{:?}", one(&written.genre)),
        ),
        (
            "compilation",
            t.compilation.to_string(),
            (written.compilation == Some(true)).to_string(),
        ),
    ];
    let mut found: Vec<String> = checks
        .into_iter()
        .filter(|(_, got, want)| got != want)
        .map(|(what, got, want)| format!("{what}: {got}, expected {want}"))
        .collect();
    check_gain(t.replay_gain, written, &mut found);
    let ms = i64::from(seconds) * 1000;
    if (read.audio.duration_ms - ms).abs() > 100 {
        found.push(format!(
            "duration: {} ms, expected {ms}",
            read.audio.duration_ms
        ));
    }
    found
}

fn check_gain(gain: tags::ReplayGain, written: &Written, found: &mut Vec<String>) {
    for (name, got, text) in [
        (
            "track gain",
            gain.track_gain,
            &written.replaygain_track_gain,
        ),
        (
            "track peak",
            gain.track_peak,
            &written.replaygain_track_peak,
        ),
        (
            "album gain",
            gain.album_gain,
            &written.replaygain_album_gain,
        ),
        (
            "album peak",
            gain.album_peak,
            &written.replaygain_album_peak,
        ),
    ] {
        let expected = text
            .as_ref()
            .map(|s| s.trim_end_matches(" dB").parse::<f64>().unwrap());
        match (got, expected) {
            (None, None) => (),
            (Some(value), Some(want)) if (value - want).abs() <= 0.005 => (),
            _ => found.push(format!("{name}: {got:?}, expected {expected:?}")),
        }
    }
}

#[test]
fn every_format_gives_its_tags_and_properties() {
    let dir = tempfile::tempdir().unwrap();
    let written = Written {
        title: Some("Eco".into()),
        artist: Some("Lena Varo feat. Eco".into()),
        artists: Some(vec!["Lena Varo".into(), "Eco".into()]),
        album: Some("Campioni".into()),
        album_artist: Some("Lena Varo".into()),
        track: Some(3),
        track_total: Some(12),
        disc: Some(1),
        disc_total: Some(2),
        year: Some(2024),
        genre: Some("Pop; Rock".into()),
        compilation: Some(true),
        cover: Some("#2050a0".into()),
        ..Written::default()
    };
    let mut failures = Vec::new();
    for (n, format) in (0u32..).zip(FORMATS) {
        let seconds = 1 + n % 3;
        let path = dir.path().join(format!("{}.{}", format.name, format.ext));
        encode(
            format,
            Tone {
                frequency: 300 + 20 * n,
                seconds,
            },
            &path,
        )
        .unwrap();
        synthlib::tags::write(&path, &written, Some(COVER.to_vec())).unwrap();
        let read = tags::read(&path).unwrap_or_else(|e| panic!("{}: {e}", format.name));
        let mut found = differences(&read, &written, seconds);
        let a = &read.audio;
        let expected = (codec_of(format.name), Some(format.sample_rate), Some(2));
        if ((a.codec, a.container), a.sample_rate, a.channels) != expected {
            found.push(format!(
                "{} {} {:?} {:?}",
                a.codec, a.container, a.sample_rate, a.channels
            ));
        }
        if format.name == "flac-24-96" && !(a.bit_depth == Some(24) && a.is_hires()) {
            found.push(format!("hi-res: {:?} bit", a.bit_depth));
        }
        failures.extend(found.into_iter().map(|f| format!("{}: {f}", format.name)));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_track_of_the_edge_library_reads_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("edge");
    edge::build(&root).unwrap();
    let scenarios = catalog::scenarios().unwrap();
    let tracks = scenarios.iter().flat_map(|s| &s.tracks);
    let mut failures = Vec::new();
    for (job, track) in edge::jobs(&scenarios).unwrap().into_iter().zip(tracks) {
        let path = root.join(&job.path);
        let read = tags::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut found = differences(&read, &job.tags, job.tone.seconds);
        // Without a title tag the title comes from the name.
        if job.tags.title.is_none() && Some(&read.title) != track.expect.title.as_ref() {
            found.push(format!(
                "title {:?}, expected {:?}",
                read.title, track.expect.title
            ));
        }
        failures.extend(
            found
                .into_iter()
                .map(|f| format!("{}: {f}", job.path.display())),
        );
    }
    let junk = root.join("Varie/2010 – Con sorprese");
    for name in ["vuoto.flac", "rotto.mp3"] {
        if let Ok(read) = tags::read(&junk.join(name)) {
            failures.push(format!("{name}: read as {read:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn symphonia_gives_the_duration_of_the_formats_it_reads() {
    let dir = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    let read_by_symphonia = [
        "flac-16-44",
        "flac-24-96",
        "alac",
        "aac",
        "mp3-cbr-320",
        "mp3-vbr",
        "vorbis",
        "wav",
        "aiff",
    ];
    for (n, name) in (0u32..).zip(read_by_symphonia) {
        let format = synthlib::format::by_name(name).unwrap();
        let seconds = 1 + n % 3;
        let path = dir.path().join(format!("{name}.{}", format.ext));
        encode(
            format,
            Tone {
                frequency: 300 + 20 * n,
                seconds,
            },
            &path,
        )
        .unwrap();
        match tags::probe(&path) {
            Ok(probed) => {
                let ms = probed.duration_ms.unwrap_or_default();
                if (ms - i64::from(seconds) * 1000).abs() > 100 || probed.channels != Some(2) {
                    failures.push(format!("{name}: {probed:?}, expected {seconds} s"));
                }
            }
            Err(e) => failures.push(format!("{name}: {e}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_file_that_is_not_audio_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("finto.mp3");
    std::fs::write(&path, "not audio").unwrap();
    assert!(tags::read(&path).is_err());
    assert!(tags::read(Path::new("/nonexistent/x.flac")).is_err());
}

//! Malformed audio files: every format, cut short or with random bytes written over its
//! tags and audio. Reading the tags or the embedded picture gives a result or an error, never a
//! panic, so a broken or hostile file fails alone and the scan goes on.

use std::path::Path;

use melodico_scanner::covers::embedded;
use melodico_scanner::tags;
use synthlib::catalog::Tags;
use synthlib::format::{FORMATS, Tone, encode};

/// A few bytes that pass for a JPEG.
const COVER: [u8; 6] = [0xFF, 0xD8, 0xFF, 0xE0, 0xFF, 0xD9];

/// The next number of a xorshift generator: the same every run.
fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

/// Reads `bytes` as the file `path`: tags and picture, whatever they give.
fn read(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap();
    let _ = tags::read(path);
    let _ = embedded(path);
}

#[test]
fn a_malformed_file_of_any_format_is_read_without_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let written = Tags {
        title: Some("Rotto".into()),
        artist: Some("Lena Varo".into()),
        album: Some("Guasti".into()),
        track: Some(1),
        ..Tags::default()
    };
    let mut seed = 0x853C_49E6_748F_EA9B;
    for format in FORMATS {
        let good = dir.path().join(format!("{}.{}", format.name, format.ext));
        encode(
            format,
            Tone {
                frequency: 440,
                seconds: 1,
            },
            &good,
        )
        .unwrap();
        synthlib::tags::write(&good, &written, Some(COVER.to_vec())).unwrap();
        let bytes = std::fs::read(&good).unwrap();
        let bad = dir.path().join(format!("rotto.{}", format.ext));
        // Cut short at every tenth.
        for tenth in 0..10 {
            read(&bad, &bytes[..bytes.len() * tenth / 10]);
        }
        // Random bytes over the start, where the tags and headers are, and anywhere.
        for n in 0..60 {
            let mut broken = bytes.clone();
            let span = if n % 2 == 0 {
                broken.len().min(4096)
            } else {
                broken.len()
            };
            for _ in 0..=(n % 16) {
                let at = usize::try_from(next(&mut seed)).unwrap() % span;
                broken[at] = next(&mut seed).to_le_bytes()[0];
            }
            read(&bad, &broken);
        }
    }
}

//! The tags of a file are read without its embedded picture: the peak RSS of the process stays far
//! below the size of the picture (Linux).

mod common;

use std::fs;

use common::tags;
use synthlib::format::{self, Tone};

const PICTURE: usize = 8 << 20;
/// The most the peak RSS may grow while the tags are read.
const LIMIT_KIB: u64 = 4 * 1024;

/// The peak RSS of the process since it was last reset, in KiB.
fn peak_kib() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

#[test]
fn the_tags_are_read_without_the_picture() {
    let dir = tempfile::tempdir().unwrap();
    let tags = tags("Uno", "Pittori", "Quadri");
    let tone = Tone {
        frequency: 440,
        seconds: 1,
    };
    let paths = ["flac-16-44", "mp3-cbr-320"].map(|name| {
        let format = format::by_name(name).unwrap();
        let path = dir.path().join(name).with_extension(format.ext);
        format::encode(format, tone, &path).unwrap();
        // Only the header of a JPEG: nothing decodes it.
        let mut picture = vec![0xFF, 0xD8, 0xFF];
        picture.resize(PICTURE, 0x55);
        synthlib::tags::write(&path, &tags, Some(picture)).unwrap();
        assert!(fs::metadata(&path).unwrap().len() > PICTURE as u64);
        path
    });

    // The peak starts again from the memory in use now. A new thread does not reuse the memory the
    // preparation freed.
    fs::write("/proc/self/clear_refs", "5").unwrap();
    let before = peak_kib();
    std::thread::spawn(move || {
        for path in paths {
            let read = melodico_scanner::tags::read(&path).unwrap();
            assert_eq!(read.title, "Uno");
        }
    })
    .join()
    .unwrap();
    let grown = peak_kib() - before;
    eprintln!("tags of two files with a picture of 8 MiB: peak RSS grew by {grown} KiB");
    assert!(grown < LIMIT_KIB, "peak RSS grew by {grown} KiB");
}

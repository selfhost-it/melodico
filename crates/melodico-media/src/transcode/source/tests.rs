use std::fs::{self, File};
use std::io::{Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use super::Source;

const FAILED: &str = "[in#0/flac @ 0x1] Error during demuxing: Input/output error";
const DAMAGED: &str = "[flac @ 0x1] invalid sync code
[in#0/flac @ 0x2] Error during demuxing: Invalid data found when processing input";

async fn check(source: Source, errors: &str) -> Result<(), String> {
    let checked = source.check(errors, Duration::from_secs(5)).await;
    checked.map_err(|e| e.to_string())
}

/// A directory stands for a file on a broken disk: it opens, and every read of it fails.
fn unreadable(dir: &Path, name: &str) -> Source {
    fs::create_dir_all(dir.join(name)).unwrap();
    Source::Path(dir.join(name))
}

#[tokio::test]
async fn a_failed_read_of_a_path_is_told_by_ffmpeg_or_by_another_read() {
    let dir = tempfile::tempdir().unwrap();
    let healthy = |name| {
        fs::write(dir.path().join(name), "audio").unwrap();
        Source::Path(dir.path().join(name))
    };
    assert_eq!(check(healthy("a.flac"), FAILED).await.unwrap_err(), FAILED);
    assert!(check(healthy("a.flac"), DAMAGED).await.is_ok());
    // ffmpeg may say so of a cut file too in this format.
    assert!(check(healthy("a.wv"), FAILED).await.is_ok());
    for (name, errors) in [("b.WV", FAILED), ("b.flac", DAMAGED)] {
        let error = check(unreadable(dir.path(), name), errors).await;
        assert!(error.unwrap_err().contains("directory"), "{name}");
    }
    // Nothing to doubt: the file is not read again.
    assert!(check(unreadable(dir.path(), "c.flac"), "").await.is_ok());
}

#[tokio::test]
async fn a_failed_read_of_an_open_file_shows_where_ffmpeg_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book");
    fs::write(&path, "audio").unwrap();
    let stopped_at = |position| {
        let mut file = File::open(&path).unwrap();
        file.seek(SeekFrom::Start(position)).unwrap();
        Source::Open(file)
    };
    assert_eq!(check(stopped_at(2), FAILED).await.unwrap_err(), FAILED);
    // Cut short: ffmpeg wanted more than there is.
    assert!(check(stopped_at(5), FAILED).await.is_ok());
    // Damaged, or the tags that follow the audio in some formats.
    assert!(check(stopped_at(2), DAMAGED).await.is_ok());
    let broken = Source::Open(File::open(dir.path()).unwrap());
    let error = check(broken, DAMAGED).await;
    assert!(error.unwrap_err().contains("directory"));
}

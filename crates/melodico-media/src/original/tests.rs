use tokio::io::AsyncReadExt;

use std::time::{Duration, UNIX_EPOCH};

use super::{Answer, Original, content_type, http_date};

/// A file of 1000 bytes, open.
async fn original() -> (tempfile::TempDir, Original) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("track.flac");
    let bytes: Vec<u8> = (0..1000u32)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    std::fs::write(&path, bytes).unwrap();
    let original = Original::open(&path).await.unwrap();
    (dir, original)
}

fn part(start: u64, end: u64) -> Answer {
    Answer::Part { start, end }
}

#[tokio::test]
async fn ranges_give_the_part_they_ask_for() {
    let (_dir, file) = original().await;
    let cases = [
        ("bytes=0-99", part(0, 99)),
        ("bytes=0-", part(0, 999)),
        ("bytes=500-599", part(500, 599)),
        ("bytes=900-", part(900, 999)),
        ("bytes=990-2000", part(990, 999)),
        ("bytes=-100", part(900, 999)),
        ("bytes=-5000", part(0, 999)),
        ("Bytes = 7-7", Answer::Whole),
        ("BYTES=7-7", part(7, 7)),
        ("bytes= 1 - 2 ", part(1, 2)),
        ("bytes=1000-", Answer::Unsatisfiable),
        ("bytes=5-4", Answer::Unsatisfiable),
        ("bytes=-0", Answer::Unsatisfiable),
        ("bytes=+1-2", Answer::Unsatisfiable),
        ("bytes=abc", Answer::Unsatisfiable),
        ("bytes=", Answer::Unsatisfiable),
        ("bytes=0-1,5-6", Answer::Whole),
        ("items=0-1", Answer::Whole),
    ];
    for (range, expected) in cases {
        assert_eq!(file.answer(Some(range), None, None), expected, "{range}");
    }
    assert_eq!(file.answer(None, None, None), Answer::Whole);
}

#[tokio::test]
async fn validators_answer_conditional_requests() {
    let (_dir, file) = original().await;
    let etag = file.etag.clone();
    assert!(etag.starts_with("\"3e8-") && etag.ends_with('"'), "{etag}");
    assert!(
        file.last_modified.ends_with(" GMT"),
        "{}",
        file.last_modified
    );
    for tags in [
        etag.clone(),
        format!("W/{etag}"),
        format!("\"x\", {etag}"),
        "*".into(),
    ] {
        assert_eq!(
            file.answer(None, None, Some(&tags)),
            Answer::NotModified,
            "{tags}"
        );
    }
    assert_eq!(file.answer(None, None, Some("\"x\"")), Answer::Whole);
    let range = Some("bytes=10-19");
    for current in [etag.as_str(), file.last_modified.as_str()] {
        assert_eq!(file.answer(range, Some(current), None), part(10, 19));
    }
    assert_eq!(file.answer(range, Some("\"old\""), None), Answer::Whole);
}

#[tokio::test]
async fn read_gives_the_bytes_of_the_part() {
    let (_dir, file) = original().await;
    let mut part = file.read(500, 10).await.unwrap();
    let mut bytes = Vec::new();
    part.read_to_end(&mut bytes).await.unwrap();
    let expected: Vec<u8> = (500..510u32)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    assert_eq!(bytes, expected);
}

#[tokio::test]
async fn a_folder_is_not_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let error = Original::open(dir.path()).await.unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn each_container_has_its_type() {
    let types = [
        ("flac", "audio/flac"),
        ("mp3", "audio/mpeg"),
        ("mp4", "audio/mp4"),
        ("aac", "audio/aac"),
        ("ogg", "audio/ogg"),
        ("wav", "audio/wav"),
        ("aiff", "audio/aiff"),
        ("wv", "audio/x-wavpack"),
        ("ape", "audio/x-ape"),
        ("unknown", "application/octet-stream"),
    ];
    for (container, expected) in types {
        assert_eq!(content_type(container), expected, "{container}");
    }
}

#[test]
fn a_time_httpdate_cannot_show_gives_1970() {
    let day = Duration::from_hours(24);
    let epoch = "Thu, 01 Jan 1970 00:00:00 GMT";
    assert_eq!(http_date(UNIX_EPOCH + day), "Fri, 02 Jan 1970 00:00:00 GMT");
    assert_eq!(http_date(UNIX_EPOCH - day), epoch);
    let year_10000 = UNIX_EPOCH + Duration::from_hours(70_389_528);
    assert_eq!(http_date(year_10000 - day), "Fri, 31 Dec 9999 00:00:00 GMT");
    assert_eq!(http_date(year_10000), epoch);
}

#[tokio::test]
async fn a_file_from_before_1970_opens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.flac");
    let old = std::fs::File::create(&path).unwrap();
    old.set_modified(UNIX_EPOCH - Duration::from_hours(24))
        .unwrap();
    let file = Original::open(&path).await.unwrap();
    assert_eq!(file.last_modified, "Thu, 01 Jan 1970 00:00:00 GMT");
}

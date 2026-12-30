use super::{Line, MAX_BYTES, MAX_LINES, embedded, open_audio, parse, read_sidecar, write_sidecar};
use lofty::{
    TextEncoding,
    config::WriteOptions,
    id3::v2::{
        BinaryFrame, Frame, FrameId, Id3v2Tag, SyncTextContentType, SynchronizedTextFrame,
        TimestampFormat, UnsynchronizedTextFrame,
    },
    prelude::{ItemKey, TagExt},
    tag::{Tag, TagType},
};
use std::fs::{self, File};
use std::io::ErrorKind;
use std::os::unix::fs::symlink;
use std::path::Path;
use synthlib::format::{self, Tone};
use tempfile::tempdir;

fn row(start: Option<u64>, text: &str) -> Line {
    Line {
        start,
        value: text.to_owned(),
    }
}

#[test]
fn cues_expand_in_time_order_with_word_markers_removed() {
    assert_eq!(
        parse(
            "\u{feff}[ar:Example]\r\n[00:30.3][00:00.01] <0:00.01>Test <00:01.00>A <x>
            [99:61]Invalid
            [00:01.203]B
            [00:01:203]C
            [00:02.30]
            [offset:+20]"
        ),
        [
            row(Some(0), "Test A <x>"),
            row(Some(1183), "B"),
            row(Some(1183), "C"),
            row(Some(2280), ""),
            row(Some(30280), "Test A <x>"),
        ]
    );
    assert_eq!(
        parse("[offset:-125]\n[120:01]X"),
        [row(Some(7_201_125), "X")]
    );
}

#[test]
fn plain_lines_have_no_timestamps_and_keep_literal_text() {
    assert_eq!(
        parse("\u{feff}  first \r\n \n  <two>\rè 三"),
        [
            row(None, "first"),
            row(None, ""),
            row(None, "<two>"),
            row(None, "è 三")
        ]
    );
    assert_eq!(parse("[ti:Name]\n[00:01.5] \n[offset:40]"), []);
    assert_eq!(parse("[00:01]bad\0text"), []);
}

#[test]
fn interludes_and_plain_paragraphs_survive_saving() {
    let dir = tempdir().unwrap();
    for (name, body) in [
        ("synced.mp3", "[00:01]First\n[00:03]\n[00:05]Second"),
        ("plain.mp3", "\nFirst\r\n\r\nSecond\n"),
    ] {
        let rows = parse(body);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].value, "");
        write_sidecar(dir.path(), Path::new(name), &rows).unwrap();
        assert_eq!(read_sidecar(dir.path(), Path::new(name)), Some(rows));
    }
    assert_eq!(parse("[00:00]\n[00:01]"), []);
    assert_eq!(parse("  \r\n\n"), []);
}

#[test]
fn expansion_size_and_line_count_are_bounded() {
    let repeated = "[00:01]".repeat(512) + &"x".repeat(1024);
    assert_eq!(parse(&repeated), []);
    assert_eq!(parse(&"x".repeat(MAX_BYTES + 1)), []);
    assert_eq!(parse(&"a\n".repeat(MAX_LINES + 1)), []);
}

#[test]
fn sidecars_require_an_existing_folder_and_round_trip_milliseconds() {
    let root = tempdir().unwrap();
    let track = Path::new("Album/CD 2/02. élève.flac");
    let lines = parse("[01:02.345]X\n[02:03.056]Y");
    assert!(write_sidecar(root.path(), track, &lines).is_err());
    assert!(!root.path().join("Album").exists());
    fs::create_dir_all(root.path().join("Album/CD 2")).unwrap();
    write_sidecar(root.path(), track, &lines).unwrap();
    assert_eq!(
        fs::read_to_string(root.path().join(track).with_extension("lrc")).unwrap(),
        "[01:02.345]X\n[02:03.056]Y\n"
    );
    assert_eq!(read_sidecar(root.path(), track), Some(lines));
}

#[test]
fn local_files_are_never_overwritten_and_lrc_wins_when_valid() {
    let folder = tempdir().unwrap();
    let root = folder.path();
    let track = Path::new("test.wav");
    let plain = parse("Plain");
    let timed = parse("[00:01]Timed");
    write_sidecar(root, track, &plain).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("test.txt")).unwrap(),
        "Plain\n"
    );
    for candidate in [&plain, &timed] {
        assert_eq!(
            write_sidecar(root, track, candidate).unwrap_err().kind(),
            ErrorKind::AlreadyExists
        );
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    fs::write(root.join("test.lrc"), "[00:01]Timed").unwrap();
    assert_eq!(read_sidecar(root, track), Some(timed));
    fs::write(root.join("test.lrc"), vec![b'x'; MAX_BYTES + 1]).unwrap();
    assert_eq!(read_sidecar(root, track), Some(plain));
}

#[test]
fn concurrent_writers_publish_one_complete_file_and_no_temporary_files() {
    let dir = tempdir().unwrap();
    let music = dir.path().join("music");
    symlink(dir.path(), &music).unwrap();
    let track = Path::new("example.mp3");
    let first = parse("First");
    let second = parse("Second");
    std::thread::scope(|scope| {
        let a = scope.spawn(|| write_sidecar(&music, track, &first));
        let b = scope.spawn(|| write_sidecar(&music, track, &second));
        let written = a.join().unwrap();
        let other = b.join().unwrap();
        let (expected, failed) = if written.is_ok() {
            (&first, other)
        } else {
            other.unwrap();
            (&second, written)
        };
        assert_eq!(failed.unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!(read_sidecar(&music, track).as_ref(), Some(expected));
    });
    assert_eq!(fs::read_dir(&music).unwrap().count(), 2);
}

#[test]
fn reject_paths_outside_the_root_and_links_in_any_component() {
    let folder = tempdir().unwrap();
    let root = folder.path();
    let other = tempdir().unwrap();
    let audio = other.path().join("track.mp3");
    fs::write(&audio, "audio").unwrap();
    fs::write(other.path().join("track.lrc"), "other").unwrap();
    symlink(other.path(), root.join("link")).unwrap();
    symlink(&audio, root.join("track.mp3")).unwrap();
    symlink(other.path().join("track.lrc"), root.join("track.lrc")).unwrap();
    for path in [
        audio.as_path(),
        Path::new("first/../track.mp3"),
        Path::new("link/track.mp3"),
        Path::new("track.mp3"),
    ] {
        assert!(open_audio(root, path).is_err());
        assert_eq!(read_sidecar(root, path), None);
        assert!(write_sidecar(root, path, &parse("local")).is_err());
    }
    assert!(!root.join("first").exists());
    assert!(!other.path().join("track.txt").exists());
}

fn tone(format: &str, path: &Path) {
    format::encode(
        format::by_name(format).unwrap(),
        Tone {
            frequency: 440,
            seconds: 1,
        },
        path,
    )
    .unwrap();
}

#[test]
fn embedded_lrc_is_not_cut_off_at_the_catalog_tag_limit() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.flac");
    tone("flac-16-44", &path);
    let mut tag = Tag::new(TagType::VorbisComments);
    let value = "x".repeat(1200);
    tag.insert_text(ItemKey::Lyrics, format!("[00:02.12]{value}"));
    tag.save_to_path(&path, WriteOptions::default()).unwrap();
    let audio = open_audio(dir.path(), Path::new("test.flac")).unwrap();
    assert_eq!(embedded(audio), [row(Some(2120), &value)]);
    let tags = crate::tags::read(&path).unwrap().tags;
    assert_eq!(tags.embedded_lyrics, Some("synced"));
    assert!(!serde_json::to_string(&tags).unwrap().contains(&value));
}

#[test]
fn use_id3_lyrics_in_milliseconds_and_fall_back_to_uslt() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("track.mp3");
    tone("mp3-cbr-320", &path);
    for unit in [TimestampFormat::MPEG, TimestampFormat::MS] {
        let mut tag = Id3v2Tag::new();
        let plain = UnsynchronizedTextFrame::new(TextEncoding::UTF8, *b"eng", "", "First");
        tag.insert(Frame::UnsynchronizedText(plain));
        let cues = SynchronizedTextFrame::new(
            TextEncoding::UTF8,
            *b"eng",
            unit,
            SyncTextContentType::Lyrics,
            None,
            vec![(1234, "Second".to_owned())],
        );
        let data = cues.as_bytes(WriteOptions::default()).unwrap();
        tag.insert(Frame::Binary(BinaryFrame::new(
            FrameId::Valid("SYLT".into()),
            data,
        )));
        tag.save_to_path(&path, WriteOptions::default()).unwrap();
        let expected = if unit == TimestampFormat::MS {
            row(Some(1234), "Second")
        } else {
            row(None, "First")
        };
        assert_eq!(embedded(File::open(&path).unwrap()), [expected]);
    }
}

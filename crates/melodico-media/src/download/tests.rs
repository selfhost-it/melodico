use async_zip::base::read1::seek::ZipArchiveReader;
use futures_util::io::{AsyncReadExt as _, Cursor};

use super::*;

#[test]
fn clean_names_suit_every_file_system() {
    for (name, cleaned) in [
        ("So What", "So What"),
        ("AC/DC: Back in Black?", "AC_DC_ Back in Black_"),
        (r#"a<b>c"d\e|f*g"#, "a_b_c_d_e_f_g"),
        ("tab\there\n", "tab_here"),
        ("  ...And Justice for All. ", "And Justice for All"),
        ("", "_"),
        ("...", "_"),
        ("CON", "_CON"),
        ("nul.flac", "_nul.flac"),
        ("com1", "_com1"),
        ("Lpt9 .mp3", "_Lpt9 .mp3"),
        ("COM10", "COM10"),
        ("Contra", "Contra"),
        ("Perché è così", "Perché è così"),
    ] {
        assert_eq!(clean(name), cleaned, "{name:?}");
    }
}

#[test]
fn a_long_name_stops_at_a_character() {
    let long = "è".repeat(150);
    let cleaned = clean(&long);
    assert!(cleaned.len() <= LONGEST);
    assert_eq!(cleaned, "è".repeat(LONGEST / 2));
    let dots = format!("{}. b", "a".repeat(LONGEST - 1));
    assert_eq!(clean(&dots), "a".repeat(LONGEST - 1));
}

#[test]
fn tracks_are_named_by_disc_number_and_title() {
    let path = "Miles Davis/Kind of Blue/01 so what.FLAC";
    assert_eq!(
        track_name(None, Some(1), "So What", path),
        "01 - So What.FLAC"
    );
    assert_eq!(
        track_name(Some(2), Some(7), "Freddie", "a.mp3"),
        "2-07 - Freddie.mp3"
    );
    assert_eq!(
        track_name(None, Some(123), "Long", "a.ogg"),
        "123 - Long.ogg"
    );
    assert_eq!(
        track_name(Some(1), None, "Untitled?", "a.m4a"),
        "Untitled_.m4a"
    );
    assert_eq!(
        track_name(None, None, "No extension", "a/file"),
        "No extension"
    );
}

#[test]
fn repeated_names_get_a_number() {
    let names = [
        "01 - A.flac",
        "01 - a.FLAC",
        "01 - A.flac",
        "B",
        "b",
        "01 - A (2).flac",
    ];
    assert_eq!(
        unique(names.map(String::from).to_vec()),
        [
            "01 - A.flac",
            "01 - a (2).FLAC",
            "01 - A (3).flac",
            "B",
            "b (2)",
            "01 - A (2) (2).flac"
        ]
    );
}

#[test]
fn the_attachment_header_keeps_every_character() {
    assert_eq!(
        attachment("Mina - Più.zip"),
        "attachment; filename=\"Mina - Pi_.zip\"; filename*=UTF-8''Mina%20-%20Pi%C3%B9.zip"
    );
}

/// The entries of `zip`, by name, with their bytes, read by a reader that checks every header,
/// size and CRC.
async fn unzip(zip: Vec<u8>) -> Vec<(String, Vec<u8>)> {
    let mut archive = ZipArchiveReader::open(Cursor::new(zip)).await.unwrap();
    let names: Vec<String> = archive
        .cdrs()
        .iter()
        .map(|cdr| cdr.insecure_file_name.as_str().expect("UTF-8").to_owned())
        .collect();
    let mut entries = Vec::new();
    for (index, name) in names.into_iter().enumerate() {
        let mut file = archive.file(index).await.unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).await.unwrap();
        entries.push((name, bytes));
    }
    entries
}

#[tokio::test]
async fn the_zip_holds_the_files_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let big: Vec<u8> = (0..3 * CHUNK + 17)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    std::fs::write(dir.path().join("1.flac"), &big).unwrap();
    std::fs::write(dir.path().join("2.mp3"), b"").unwrap();
    let entry = |name: &str, file: &str| Entry {
        name: format!("Miles Davis - Kind of Blue/{name}"),
        path: dir.path().join(file),
    };
    let entries = vec![
        entry("01 - So What.flac", "1.flac"),
        entry("02 - Gone.flac", "gone.flac"),
        entry("03 - Perché.mp3", "2.mp3"),
    ];
    let mut out = Vec::new();
    zip(entries, &mut out).await.unwrap();

    let found = unzip(out).await;
    assert_eq!(
        found,
        [
            (
                "Miles Davis - Kind of Blue/01 - So What.flac".to_owned(),
                big
            ),
            (
                "Miles Davis - Kind of Blue/03 - Perché.mp3".to_owned(),
                Vec::new()
            ),
        ]
    );
}

#[tokio::test]
async fn each_entry_has_the_time_of_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("1.flac");
    let file = std::fs::File::create(&path).unwrap();
    let modified = jiff::civil::date(2026, 12, 12)
        .at(11, 1, 42, 0)
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .unwrap();
    let modified = SystemTime::try_from(modified.timestamp()).unwrap();
    file.set_modified(modified).unwrap();
    let entries = vec![Entry {
        name: "1.flac".to_owned(),
        path,
    }];
    let mut out = Vec::new();
    zip(entries, &mut out).await.unwrap();

    // The first local header: MS-DOS time and date at bytes 10 to 13, the second halved.
    let time = u16::from_le_bytes([out[10], out[11]]);
    let date = u16::from_le_bytes([out[12], out[13]]);
    assert_eq!(time, (11 << 11) | (1 << 5) | (42 >> 1));
    assert_eq!(date, ((2026 - 1980) << 9) + (12 << 5) + 12);
    // The format holds no year before 1980: the entry keeps the default rather than a wrong date.
    assert!(zip_date(SystemTime::UNIX_EPOCH).is_none());
}

#[tokio::test]
async fn an_unreadable_file_stops_the_zip() {
    let dir = tempfile::tempdir().unwrap();
    let entries = vec![Entry {
        name: "a directory".to_owned(),
        path: dir.path().to_owned(),
    }];
    assert!(zip(entries, Vec::new()).await.is_err());
}

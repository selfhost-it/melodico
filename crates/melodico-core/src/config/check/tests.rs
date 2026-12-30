use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::{LAYOUT, PROBE, low_space};
use crate::config::Config;

fn config(data_dir: &Path, music_dir: &Path, audiobooks_dir: &Path) -> Config {
    toml::from_str(&format!(
        "data_dir = '{}'\nmusic_dir = '{}'\naudiobooks_dir = '{}'\n",
        data_dir.display(),
        music_dir.display(),
        audiobooks_dir.display()
    ))
    .expect("a valid configuration")
}

/// The warnings about the music folders: the one about free space depends on the machine.
fn about_folders(warnings: Vec<String>) -> Vec<String> {
    warnings
        .into_iter()
        .filter(|w| !w.starts_with("data_dir: "))
        .collect()
}

#[test]
fn a_missing_data_dir_is_created_with_its_folders() {
    let root = tempfile::tempdir().expect("a temporary directory");
    let data = root.path().join("var/lib/melodico");
    let warnings = config(&data, root.path(), root.path())
        .check_dirs()
        .expect("a writable data_dir");
    assert_eq!(about_folders(warnings), Vec::<String>::new());
    assert!(data.join("openlibrary").is_dir());
    for folder in LAYOUT {
        assert!(data.join(folder).is_dir(), "{folder}");
    }
    let mode = fs::metadata(data.join("secrets"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
    assert!(
        !data.join(PROBE).exists(),
        "the write check leaves no file behind"
    );
}

#[test]
fn secrets_is_closed_again_at_every_start() {
    let root = tempfile::tempdir().expect("a temporary directory");
    let secrets = root.path().join("secrets");
    fs::create_dir(&secrets).unwrap();
    fs::set_permissions(&secrets, fs::Permissions::from_mode(0o755)).unwrap();
    config(root.path(), root.path(), root.path())
        .check_dirs()
        .expect("a writable data_dir");
    let mode = fs::metadata(&secrets).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn less_than_one_gib_free_is_a_warning() {
    let dir = Path::new("/var/lib/melodico");
    assert_eq!(
        low_space(dir, (1 << 30) - 1).as_deref(),
        Some("data_dir: /var/lib/melodico has 1023 MiB free, less than 1 GiB")
    );
    assert_eq!(low_space(dir, 1 << 30), None);
}

#[test]
fn a_data_dir_that_cannot_be_written_stops_the_startup() {
    let root = tempfile::tempdir().expect("a temporary directory");
    let file = root.path().join("file");
    fs::write(&file, b"").expect("a file");
    let data = file.join("data");
    let error = config(&data, root.path(), root.path())
        .check_dirs()
        .expect_err("a data_dir inside a file");
    assert!(error.starts_with("data_dir: "), "{error}");
    assert!(error.contains(&data.display().to_string()), "{error}");
}

#[test]
fn unreadable_music_folders_are_warnings() {
    let root = tempfile::tempdir().expect("a temporary directory");
    let warnings = config(
        root.path(),
        &root.path().join("music"),
        &root.path().join("books"),
    )
    .check_dirs()
    .expect("a writable data_dir");
    let warnings = about_folders(warnings);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].starts_with("music_dir: "), "{warnings:?}");
    assert!(warnings[1].starts_with("audiobooks_dir: "), "{warnings:?}");
}

#[test]
fn lyrics_mirror_is_separate_even_with_links_or_uncreated_directories() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mirror = root.join("lyrics");
    let music = root.join("music");
    let books = root.join("books");
    let data = root.join("data");
    let mut setup = config(&data, &music, &books);
    setup.lyrics_dir = Some(mirror.clone());
    assert!(setup.legacy_lyrics_dir().is_err(), "missing directory");
    setup
        .check_dirs()
        .expect("a missing legacy mirror allows startup");
    assert!(!mirror.exists());
    fs::create_dir(&mirror).unwrap();
    fs::create_dir(&music).unwrap();
    std::os::unix::fs::symlink(&mirror, &books).unwrap();
    assert!(
        setup
            .legacy_lyrics_dir()
            .unwrap_err()
            .contains("audiobooks_dir")
    );
    setup.audiobooks_dir = None;
    setup.data_dir = books.join("uncreated");
    assert!(setup.legacy_lyrics_dir().unwrap_err().contains("data_dir"));
    assert!(!setup.data_dir.exists());
    setup.data_dir = data;
    for bad in [&books, &music, &root] {
        setup.lyrics_dir = Some(bad.clone());
        assert!(
            setup
                .legacy_lyrics_dir()
                .unwrap_err()
                .contains("lyrics_dir")
        );
    }
    setup.lyrics_dir = Some(mirror.clone());
    assert_eq!(setup.legacy_lyrics_dir().unwrap(), Some(mirror.as_path()));
    assert_eq!(fs::read_dir(mirror).unwrap().count(), 0);
}

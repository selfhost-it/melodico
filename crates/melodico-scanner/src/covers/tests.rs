use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::Path;

use lofty::file::FileType;

use super::embedded::ape_picture;
use super::{Cover, choose, hash, hash_file, read};

fn folder_image(dir: &Path) -> Option<String> {
    super::folder_image(dir).unwrap()
}

#[test]
fn a_folder_image_is_cover_folder_or_front_in_any_case() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(folder_image(dir.path()), None);
    for name in ["notes.txt", "back.jpg", "cover.gif", "cover", "Front.WEBP"] {
        fs::write(dir.path().join(name), b"x").unwrap();
    }
    assert_eq!(folder_image(dir.path()).as_deref(), Some("Front.WEBP"));
    fs::write(dir.path().join("folder.png"), b"x").unwrap();
    assert_eq!(folder_image(dir.path()).as_deref(), Some("folder.png"));
    fs::write(dir.path().join("COVER.Jpeg"), b"x").unwrap();
    assert_eq!(folder_image(dir.path()).as_deref(), Some("COVER.Jpeg"));
    fs::write(dir.path().join("cover.jpg"), b"x").unwrap();
    assert_eq!(folder_image(dir.path()).as_deref(), Some("cover.jpg"));
}

#[test]
fn a_folder_or_a_broken_link_named_like_an_image_is_not_one() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("cover.jpg")).unwrap();
    symlink("gone.png", dir.path().join("cover.png")).unwrap();
    assert_eq!(folder_image(dir.path()), None);
}

#[test]
fn a_file_the_system_cannot_read_is_told_from_one_without_a_picture() {
    let root = tempfile::tempdir().unwrap();
    // It opens, and cannot be read.
    fs::create_dir(root.path().join("folder.flac")).unwrap();
    fs::write(root.path().join("text.flac"), b"no audio").unwrap();
    for (first, unread) in [
        (Some("folder.flac"), true),
        (Some("gone.flac"), true),
        (Some("text.flac"), false),
        (None, false),
    ] {
        let chosen = choose(root.path(), "", first);
        assert_eq!(chosen, (Cover::NONE, unread), "{first:?}");
    }
}

#[test]
fn a_folder_the_system_cannot_look_into_is_told_from_one_without_an_image() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("text.flac"), b"no audio").unwrap();
    // A file is no folder to list. Without a present track the folder may be gone for good.
    for (first, unread) in [(Some("text.flac"), true), (None, false)] {
        let chosen = choose(root.path(), "text.flac", first);
        assert_eq!(chosen, (Cover::NONE, unread), "{first:?}");
    }
    // A link to itself: the folder has an image, which the system cannot look at.
    symlink("cover.jpg", root.path().join("cover.jpg")).unwrap();
    let chosen = choose(root.path(), "", Some("text.flac"));
    assert_eq!(chosen, (Cover::NONE, true));
}

#[test]
fn an_ape_tag_the_system_cannot_read_is_told_from_a_file_without_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("text.ape");
    for file_type in [FileType::Ape, FileType::WavPack] {
        // Too short: lofty seeks before its start.
        fs::write(&path, b"no audio").unwrap();
        let mut file = File::open(&path).unwrap();
        assert_eq!(ape_picture(&mut file, file_type).unwrap(), None);
        // Open for writing only.
        fs::write(&path, [0; 1024]).unwrap();
        let mut file = File::options().write(true).open(&path).unwrap();
        ape_picture(&mut file, file_type).unwrap_err();
    }
}

#[test]
fn the_hash_is_the_sha256_of_the_content() {
    assert_eq!(
        hash(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn the_hash_of_a_file_is_the_one_of_its_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cover.jpg");
    // More than one piece, the last one not full.
    let bytes: Vec<u8> = (0..=250).cycle().take(200_000).collect();
    for bytes in [&bytes[..], b""] {
        fs::write(&path, bytes).unwrap();
        assert_eq!(hash_file(&path).unwrap(), hash(bytes));
    }
}

#[test]
fn a_deezer_cover_is_read_from_the_archive_by_album_id_only() {
    let (music, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let deezer = data.path().join("deezer");
    fs::create_dir_all(deezer.join("covers")).unwrap();
    fs::write(deezer.join("covers/302127.jpg"), b"jpeg").unwrap();
    fs::write(data.path().join("secret.jpg"), b"secret").unwrap();
    assert_eq!(
        read(Some(music.path()), &deezer, "deezer", "302127").unwrap(),
        b"jpeg"
    );
    for reference in ["", "../../secret", "1/../../secret"] {
        assert!(read(Some(music.path()), &deezer, "deezer", reference).is_err());
    }
    assert!(read(Some(music.path()), &deezer, "none", "").is_err());
    assert!(read(None, &deezer, "deezer", "302127").is_ok());
}

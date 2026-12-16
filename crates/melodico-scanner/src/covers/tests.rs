use std::fs;

use super::{folder_image, hash, hash_file, read};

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
fn a_folder_named_like_an_image_is_not_one() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("cover.jpg")).unwrap();
    assert_eq!(folder_image(dir.path()), None);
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

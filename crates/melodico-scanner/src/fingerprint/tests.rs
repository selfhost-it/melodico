use std::fs;

use super::fingerprint;

/// 400 KiB of bytes that differ from block to block.
fn audio() -> Vec<u8> {
    (0..400 * 1024u32)
        .map(|i| ((i % 251) ^ (i / 4096)).to_le_bytes()[0])
        .collect()
}

#[test]
fn a_copy_elsewhere_has_the_same_fingerprint() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.flac"), dir.path().join("b.flac"));
    fs::write(&a, audio()).unwrap();
    fs::copy(&a, &b).unwrap();
    let found = fingerprint(&a).unwrap();
    assert_eq!(found, fingerprint(&b).unwrap());
    assert!(found.starts_with("409600:"), "{found}");
    assert_eq!(found.len(), "409600:".len() + 32);
}

#[test]
fn a_change_in_the_head_or_tail_keeps_it_and_one_in_the_middle_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.flac");
    let original = audio();
    fs::write(&path, &original).unwrap();
    let before = fingerprint(&path).unwrap();

    let mut tagged = original.clone();
    tagged[..1000].fill(7);
    tagged[400 * 1024 - 1000..].fill(9);
    fs::write(&path, &tagged).unwrap();
    assert_eq!(fingerprint(&path).unwrap(), before);

    let mut edited = original;
    edited[200 * 1024 + 10] ^= 1;
    fs::write(&path, &edited).unwrap();
    assert_ne!(fingerprint(&path).unwrap(), before);
}

#[test]
fn small_and_empty_files_have_one_too() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.flac");
    fs::write(&path, b"").unwrap();
    // The XXH3-128 of no bytes, from the reference implementation.
    assert_eq!(
        fingerprint(&path).unwrap(),
        "0:99aa06d3014798d86001c324468d497f"
    );
    fs::write(&path, b"tiny").unwrap();
    assert!(fingerprint(&path).unwrap().starts_with("4:"));
}

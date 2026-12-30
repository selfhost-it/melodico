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

#[cfg(target_os = "linux")]
#[test]
fn a_reported_size_of_zero_does_not_hide_a_read_error() {
    // Opens and reports zero bytes, but a read at offset zero fails.
    let path = std::path::Path::new("/proc/self/mem");
    assert_eq!(fs::metadata(path).unwrap().len(), 0);
    assert!(fingerprint(path).is_err());
}

#[test]
fn the_original_samples_can_be_checked_after_a_head_or_tail_resize() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("short.flac");
    let original = &audio()[..24000];
    let size = original.len() as u64;
    let padding = [0; 1024];
    fs::write(&path, original).unwrap();
    let expected = super::sample(&mut fs::File::open(&path).unwrap(), size, 0).unwrap();
    for (bytes, shift) in [
        ([padding.as_slice(), original].concat(), 1024),
        ([original, padding.as_slice()].concat(), 0),
        (original[1024..].to_vec(), -1024),
    ] {
        fs::write(&path, bytes).unwrap();
        let actual = super::sample(&mut fs::File::open(&path).unwrap(), size, shift).unwrap();
        assert_eq!(actual, expected);
    }
}

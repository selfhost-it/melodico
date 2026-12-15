use std::fs;

use super::folder_of;

#[test]
fn a_change_scans_its_album_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("B/CD2")).unwrap();
    fs::create_dir_all(root.join("C")).unwrap();
    fs::write(root.join("C/cover.jpg"), b"x").unwrap();
    let folder = |path: &str| folder_of(root, &root.join(path));
    // A file, also a removed one; a disc folder is part of its album.
    assert_eq!(folder("A/CD1/01.flac").as_deref(), Some("A"));
    assert_eq!(folder("B/CD2").as_deref(), Some("B"));
    assert_eq!(folder("C/cover.jpg").as_deref(), Some("C"));
    // A removed folder.
    assert_eq!(folder("D/E").as_deref(), Some("D/E"));
    assert_eq!(folder("01.mp3").as_deref(), Some(""));
    for skipped in [
        ".hidden/01.flac",
        "A/.01.flac.part",
        "@eaDir/A",
        "A/@eaDir/x.jpg",
    ] {
        assert_eq!(folder(skipped), None, "{skipped}");
    }
    assert_eq!(folder_of(root, &root.with_file_name("elsewhere")), None);
}

use std::os::unix::fs::symlink;

use super::*;

#[test]
fn a_path_stays_in_the_music_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    fs::create_dir_all(root.join("Artist/Album")).unwrap();
    fs::create_dir(dir.path().join("secret")).unwrap();
    symlink(dir.path().join("secret"), root.join("out")).unwrap();
    symlink(root.join("Artist"), root.join("in")).unwrap();
    let real = root.canonicalize().unwrap();
    assert_eq!(resolve(&root, "").unwrap().0, real);
    assert_eq!(
        resolve(&root, "Artist/Album").unwrap().0,
        real.join("Artist/Album")
    );
    assert_eq!(
        resolve(&root, "in/Album").unwrap().0,
        real.join("Artist/Album")
    );
    for path in [
        "..",
        "Artist/../..",
        "/etc",
        "./Artist",
        "Artist/./Album",
        "Artist//Album",
        "Artist/.",
        "out",
        "out/x/..",
    ] {
        let error = resolve(&root, path).unwrap_err();
        assert_eq!(error.code, "invalid_path", "{path}");
    }
    for path in ["missing", "out/missing"] {
        let error = resolve(&root, path).unwrap_err();
        assert_eq!(error.code, "not_found", "{path}");
    }
}

#[test]
fn the_listing_keeps_folders_first_and_leaves_out_hidden_names_and_links_outside() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    fs::create_dir_all(root.join("b folder")).unwrap();
    fs::write(root.join("A.FLAC"), b"abc").unwrap();
    fs::write(root.join("cover.jpg"), b"jpeg").unwrap();
    fs::write(root.join(".hidden.mp3"), b"").unwrap();
    fs::write(dir.path().join("secret.mp3"), b"").unwrap();
    symlink(dir.path().join("secret.mp3"), root.join("leak.mp3")).unwrap();
    symlink(root.join("cover.jpg"), root.join("same.jpg")).unwrap();
    let real = root.canonicalize().unwrap();
    let listed = read(&real, &real).unwrap();
    let names: Vec<_> = listed.iter().map(|e| (e.0.as_str(), e.1, e.2)).collect();
    assert_eq!(
        names,
        [
            ("b folder", Kind::Folder, 0),
            ("A.FLAC", Kind::Audio, 3),
            ("cover.jpg", Kind::Other, 4),
            ("same.jpg", Kind::Other, 4),
        ]
    );
}

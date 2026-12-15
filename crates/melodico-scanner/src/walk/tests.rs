use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use super::{Found, Tally, walk, walk_scope};
use crate::scope::Scope;

fn touch(root: &Path, path: &str, bytes: usize) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![0u8; bytes]).unwrap();
}

fn paths(found: &[Found]) -> Vec<&str> {
    let mut paths: Vec<_> = found.iter().map(|f| f.path.as_str()).collect();
    paths.sort_unstable();
    paths
}

#[test]
fn it_finds_audio_files_with_their_size_and_time() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for ext in super::EXTENSIONS {
        touch(root, &format!("A/x.{ext}"), 3);
    }
    touch(root, "A/B/upper.FLAC", 7);
    touch(root, "A/cover.jpg", 1);
    touch(root, "A/notes.txt", 1);
    touch(root, "A/no extension", 1);
    let found = walk(root);
    assert_eq!(found.unreadable, Vec::<String>::new());
    assert_eq!(found.files.len(), 13);
    let upper = found
        .files
        .iter()
        .find(|f| f.path == "A/B/upper.FLAC")
        .unwrap();
    assert_eq!(upper.size, 7);
    let modified = fs::metadata(root.join("A/B/upper.FLAC"))
        .unwrap()
        .modified()
        .unwrap();
    let secs = modified
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert_eq!(upper.mtime, i64::try_from(secs).unwrap());
}

#[test]
fn it_skips_hidden_nas_and_trash_folders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "A/01.flac", 1);
    for skipped in [
        "A/.hidden.flac",
        "A/._01.flac",
        "A/.dir/01.flac",
        "A/@eaDir/01.flac",
        ".Trash-1000/files/01.mp3",
        "$RECYCLE.BIN/S-1/01.mp3",
        "lost+found/#42.flac",
    ] {
        touch(root, skipped, 1);
    }
    let found = walk(root);
    assert_eq!(paths(&found.files), ["A/01.flac"]);
}

#[test]
fn it_follows_links_to_files_but_not_to_folders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "A/01.flac", 5);
    symlink("A/01.flac", root.join("link.flac")).unwrap();
    fs::create_dir(root.join("L")).unwrap();
    symlink("../A", root.join("L/A")).unwrap();
    symlink("../A", root.join("L/folder.flac")).unwrap();
    let found = walk(root);
    assert_eq!(paths(&found.files), ["A/01.flac", "link.flac"]);
    assert_eq!(found.files.iter().map(|f| f.size).sum::<u64>(), 10);
}

#[test]
fn it_skips_names_that_are_not_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "A/01.flac", 1);
    let bad = OsStr::from_bytes(b"bad \xff.flac");
    fs::write(root.join("A").join(bad), b"x").unwrap();
    fs::create_dir(root.join(OsStr::from_bytes(b"\xfe"))).unwrap();
    fs::write(root.join(OsStr::from_bytes(b"\xfe")).join("02.flac"), b"x").unwrap();
    let found = walk(root);
    assert_eq!(paths(&found.files), ["A/01.flac"]);
    assert_eq!(found.unreadable, Vec::<String>::new());
}

#[test]
fn an_unreadable_folder_is_reported_and_the_walk_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "A/01.flac", 1);
    touch(root, "B/01.flac", 1);
    let locked = root.join("B");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // root reads every folder: nothing to test then.
    let readable = fs::read_dir(&locked).is_ok();
    let found = walk(root);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if readable {
        return;
    }
    assert_eq!(paths(&found.files), ["A/01.flac"]);
    assert_eq!(found.unreadable, ["B"]);
}

#[test]
fn a_missing_root_is_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    let found = walk(&dir.path().join("gone"));
    assert_eq!(found.files, Vec::<Found>::new());
    assert_eq!(found.unreadable, [""]);
}

#[test]
fn a_partial_walk_skips_what_the_full_walk_skips() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "A/01.flac", 1);
    touch(root, "A/CD1/01.flac", 1);
    touch(root, "B/01.flac", 1);
    touch(root, ".hidden/01.flac", 1);
    touch(root, "@eaDir/01.flac", 1);
    symlink(root.join("B"), root.join("L")).unwrap();
    let scope = Scope::partial(["A", ".hidden", "@eaDir", "L", "Gone"].map(str::to_owned));
    let found = walk_scope(root, &scope, &Tally::default());
    assert_eq!(paths(&found.files), ["A/01.flac", "A/CD1/01.flac"]);
    assert_eq!(found.unreadable, Vec::<String>::new());
    assert!(!found.empty_root);
    let empty = tempfile::tempdir().unwrap();
    assert!(walk_scope(empty.path(), &scope, &Tally::default()).empty_root);
}

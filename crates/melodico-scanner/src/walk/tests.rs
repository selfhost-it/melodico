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

#[tokio::test]
async fn an_interrupted_listing_protects_only_its_folder_and_counts_a_failure() {
    use melodico_core::db::testing::temp_db;
    use melodico_core::events::Events;
    use synthlib::format::{Tone, by_name, encode};

    let (_data, db) = temp_db().await;
    let events = Events::default();
    let music = tempfile::tempdir().unwrap();
    let root = music.path();
    for folder in ["A", "B"] {
        fs::create_dir(root.join(folder)).unwrap();
        for n in 0..4 {
            let path = root.join(format!("{folder}/{n}.flac"));
            encode(
                by_name("flac-16-44").unwrap(),
                Tone {
                    frequency: 300 + 10 * n,
                    seconds: 1,
                },
                &path,
            )
            .unwrap();
        }
    }
    assert_eq!(crate::scan(&db, &events, root).await.unwrap().added, 8);
    fs::remove_file(root.join("B/3.flac")).unwrap();
    // jwalk reports a failed read_dir item with the depth but no name.
    // Replace the second entry in A with that error, keeping its siblings.
    let mut seen = 0;
    let listing = super::entries(root, super::is_audio).map(|result| {
        let entry = result?;
        if entry.parent_path() == root.join("A") {
            seen += 1;
            if seen == 2 {
                return Err((entry.depth, None, None));
            }
        }
        Ok(entry)
    });
    let walked = super::collect(root, &Tally::default(), listing);
    assert_eq!(seen, 4);
    let status = crate::progress::Status::new(&(), None);
    let report = crate::scan::apply_walk(&db, &events, root, &Scope::Full, status, walked, None)
        .await
        .unwrap();
    let missing: Vec<String> =
        sqlx::query_scalar("SELECT path FROM tracks WHERE missing_since IS NOT NULL ORDER BY path")
            .fetch_all(db.read())
            .await
            .unwrap();
    assert_eq!(
        (report.failed, report.missing, missing),
        (1, 1, vec!["B/3.flac".to_owned()])
    );
}

#[test]
fn an_interrupted_root_listing_protects_the_root_even_through_a_symlink() {
    let dir = tempfile::tempdir().unwrap();
    touch(dir.path(), "music/A/track.flac", 1);
    let root = dir.path().join("link");
    symlink(dir.path().join("music"), &root).unwrap();
    let listing = super::entries(&root, super::is_audio).chain([Err((1, None, None))]);
    let result = super::collect(&root, &Tally::default(), listing);
    assert_eq!(paths(&result.files), ["A/track.flac"]);
    assert_eq!(result.unreadable, [""]);
}

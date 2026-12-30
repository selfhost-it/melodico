use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::*;

fn permissions(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn config() -> Config {
    toml::from_str("data_dir = '/unused'").unwrap()
}

#[test]
fn distinguishes_an_unconfigured_missing_or_invalid_root() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = config();
    cfg.music_dir = Some(dir.path().join("music"));
    let books = MediaRoot::Audiobooks.preliminary(&cfg);
    assert_eq!(books.access, RootAccess::Unconfigured);
    assert_eq!(books.reason, None);
    let music = MediaRoot::Music.preliminary(&cfg);
    assert_eq!(music.root, MediaRoot::Music);
    assert_eq!(music.access, RootAccess::Unreachable);
    assert_eq!(music.reason, Some(Reason::Missing));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);

    let file = dir.path().join("music");
    fs::write(&file, b"preserve").unwrap();
    assert_eq!(
        MediaRoot::Music.preliminary(&cfg).reason,
        Some(Reason::NotDirectory)
    );
    assert_eq!(fs::read(file).unwrap(), b"preserve");
}

#[test]
fn checks_only_the_root_without_writing_and_refreshes_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let album = dir.path().join("private");
    fs::create_dir(&album).unwrap();
    permissions(&album, 0);
    let mut cfg = config();
    cfg.music_dir = Some(dir.path().to_owned());
    cfg.audiobooks_dir = Some(album.clone());
    let before = fs::metadata(dir.path()).unwrap().modified().unwrap();
    let start = jiff::Timestamp::now().as_second();
    let music = MediaRoot::Music.preliminary(&cfg);
    assert_eq!(music.access, RootAccess::AppearsWritable);
    assert!(music.checked_at >= start);
    assert_eq!(
        fs::metadata(dir.path()).unwrap().modified().unwrap(),
        before
    );
    let privileged = fs::read_dir(&album).is_ok();
    let hidden = MediaRoot::Audiobooks.preliminary(&cfg);
    permissions(&album, 0o400);
    let no_search = MediaRoot::Audiobooks.preliminary(&cfg);
    permissions(&album, 0o500);
    let readonly = MediaRoot::Audiobooks.preliminary(&cfg);
    permissions(&album, 0o700);
    if !privileged {
        assert_eq!(hidden.access, RootAccess::Unreadable);
        assert_eq!(no_search.access, RootAccess::Unreadable);
        assert_eq!(readonly.access, RootAccess::ReadOnly);
        assert_eq!(readonly.reason, Some(Reason::PermissionDenied));
    }
    assert_eq!(
        MediaRoot::Audiobooks.preliminary(&cfg).access,
        RootAccess::AppearsWritable
    );
    fs::remove_dir(&album).unwrap();
    assert_eq!(
        MediaRoot::Audiobooks.preliminary(&cfg).access,
        RootAccess::Unreachable
    );
}

#[test]
fn mount_and_unexpected_errors_have_distinct_reasons() {
    // Simulate kernel failures without requiring mount privileges.
    assert_eq!(
        failure(Errno::ROFS, true),
        (RootAccess::ReadOnly, Some(Reason::ReadOnlyMount))
    );
    assert_eq!(
        failure(Errno::IO, true),
        (RootAccess::Inconclusive, Some(Reason::Io))
    );
    assert_eq!(Reason::from(Errno::NOSPC), Reason::OutOfSpace);
}

#[test]
fn failures_count_works_and_keep_only_the_affected_folders() {
    let mut failures = WriteFailures::default();
    let first = Path::new("A/CD1");
    let second = Path::new("A/CD2");
    for bad in ["/outside", "A/../B"] {
        assert!(failures.record(1, Path::new(bad), Reason::Io).is_err());
    }
    assert_eq!(failures.affected_works(), 0);
    failures.record(1, first, Reason::PermissionDenied).unwrap();
    failures.record(1, first, Reason::OutOfSpace).unwrap();
    failures.record(1, second, Reason::Missing).unwrap();
    failures
        .record(2, Path::new("B"), Reason::ReadOnlyMount)
        .unwrap();
    assert_eq!(failures.affected_works(), 2);
    assert_eq!(failures.folders().count(), 3);
    assert_eq!(
        failures.folders().next(),
        Some((1, first, Reason::OutOfSpace))
    );
    failures.clear(1, first);
    assert_eq!(failures.affected_works(), 2);
    failures.clear(1, second);
    assert_eq!(failures.affected_works(), 1);
    assert_eq!(
        failures.folders().next(),
        Some((2, Path::new("B"), Reason::ReadOnlyMount))
    );
}

#[test]
fn rechecks_retain_a_cleanup_failure_until_the_folder_recovers() {
    let mut failures = WriteFailures::default();
    let path = Path::new("Album");
    failures.record(10, path, Reason::PermissionDenied).unwrap();
    assert_eq!(failures.stage(10, path), None);
    let mut report = probe::Report {
        root: Ok(()),
        checked_at: 12,
        folders: BTreeMap::new(),
    };
    report.folders.insert(
        path.to_owned(),
        Err(probe::Failure {
            stage: probe::Stage::Remove,
            reason: Reason::Io,
        }),
    );
    failures.apply(&report);
    report.folders.clear();
    failures.apply(&report);
    assert_eq!(failures.stage(10, path), Some(probe::Stage::Remove));
    assert_eq!(failures.folders().next(), Some((10, path, Reason::Io)));
    report.folders.insert(path.to_owned(), Ok(()));
    failures.apply(&report);
    assert_eq!(failures.affected_works(), 0);
}

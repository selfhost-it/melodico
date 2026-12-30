use std::fs;
use std::os::unix::fs::symlink;
use std::thread;

use super::*;

#[test]
fn simultaneous_checks_preserve_data_and_leave_no_probe_behind() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let existing = path.join(".melodico-write-check");
    fs::write(&existing, b"preserve").unwrap();
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| assert_eq!(check(path, Request::Select).root, Ok(())));
        }
    });
    assert_eq!(fs::read(existing).unwrap(), b"preserve");
    assert_eq!(fs::read_dir(path).unwrap().count(), 1);
}

#[test]
fn only_recheck_visits_failed_folders_and_never_follows_child_links() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let outside = tempfile::tempdir().unwrap();
    let link = root.join("link");
    let known = root.join("A/CD1");
    let healthy = root.join("B");
    fs::create_dir_all(&known).unwrap();
    fs::create_dir(&healthy).unwrap();
    symlink(outside.path(), &link).unwrap();
    let untouched = |p: &Path| fs::metadata(p).unwrap().modified().unwrap();
    let before = (untouched(&healthy), untouched(outside.path()));
    let mut problems = WriteFailures::default();
    for (id, path) in [(1, "A/CD1"), (2, "gone"), (3, "link"), (4, "")] {
        problems.record(id, Path::new(path), Reason::Io).unwrap();
    }

    let select = check(root, Request::Select);
    assert_eq!(select.root, Ok(()));
    assert!(select.folders.is_empty());
    let report = check(root, Request::Recheck(&problems));
    assert_eq!(report.root, Ok(()));
    assert_eq!(report.folders.len(), 3);
    assert_eq!(report.outcome(Path::new("A/CD1")), Some(Ok(())));
    assert_eq!(report.outcome(Path::new("B")), None);
    assert_eq!(
        report.folders[Path::new("gone")].unwrap_err().reason,
        Reason::Missing
    );
    assert_eq!(
        report.folders[Path::new("link")].unwrap_err().stage,
        Stage::OpenFolder
    );
    assert_eq!(problems.affected_works(), 4, "a probe never retries a save");
    assert_eq!(before, (untouched(&healthy), untouched(outside.path())));
    assert!(link.is_symlink());
    assert!(!root.join("gone").exists());
    assert_eq!(fs::read_dir(known).unwrap().count(), 0);
}

#[test]
fn a_missing_root_stays_missing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gone");
    let report = check(&path, Request::Select);
    assert_eq!(report.root.unwrap_err().reason, Reason::Missing);
    assert!(!path.exists());
}

#[test]
fn creation_collisions_leave_existing_links_and_files_intact() {
    let dir = tempfile::tempdir().unwrap();
    let folder = open(dir.path(), DIR, Mode::empty()).unwrap();
    let original = dir.path().join("existing");
    fs::write(&original, b"original").unwrap();
    symlink(&original, dir.path().join("link")).unwrap();
    for name in ["existing", "link"] {
        let result = private_probe(&folder, name, |_| panic!("must not open"));
        assert_eq!(result.unwrap_err().stage, Stage::Create);
    }
    assert_eq!(fs::read(original).unwrap(), b"original");
    assert!(dir.path().join("link").is_symlink());
}

#[test]
fn write_failures_still_clean_up_and_a_replaced_file_is_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let folder = open(dir.path(), DIR, Mode::empty()).unwrap();
    let path = dir.path().join("scratch/probe");
    let failure = private_probe(&folder, "scratch", |_| Err(Errno::NOSPC)).unwrap_err();
    assert_eq!(failure.stage, Stage::Write);
    assert_eq!(failure.reason, Reason::OutOfSpace);
    assert!(!path.exists());
    let result = private_probe(&folder, "scratch", |_| {
        fs::remove_file(&path).unwrap();
        fs::write(&path, b"replacement").unwrap();
        Ok(())
    });
    assert_eq!(result.unwrap_err().stage, Stage::Remove);
    assert_eq!(fs::read(path).unwrap(), b"replacement");
}

#[test]
fn fallback_pins_a_private_directory_and_never_unlinks_a_swapped_entry() {
    let dir = tempfile::tempdir().unwrap();
    let folder = open(dir.path(), DIR, Mode::empty()).unwrap();
    let path = dir.path().join("scratch");
    private_probe(&folder, "scratch", write_probe).unwrap();
    assert!(!path.exists());
    let result = private_probe(&folder, "scratch", |fd| {
        fs::rename(&path, dir.path().join("moved")).unwrap();
        fs::write(&path, b"preserve").unwrap();
        write_probe(fd)
    });
    assert_eq!(result.unwrap_err().stage, Stage::Remove);
    assert_eq!(fs::read(path).unwrap(), b"preserve");
    assert_eq!(fs::read_dir(dir.path().join("moved")).unwrap().count(), 0);
}

#[test]
fn fallback_fails_closed_when_other_accounts_can_replace_the_scratch_folder() {
    use crate::config::media::{MediaRoot, RootAccess};
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let folder = open(dir.path(), DIR, Mode::empty()).unwrap();
    for mode in [0o775, 0o777] {
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(mode)).unwrap();
        let access = MediaRoot::Music.preliminary_at(Some(dir.path()));
        assert_eq!(access.access, RootAccess::AppearsWritable);
        let result = private_probe(&folder, "scratch", |_| panic!("must not create a file"));
        assert_eq!(
            result,
            Err(Failure {
                stage: Stage::Create,
                reason: Reason::ProbeUnsupported,
            })
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}

use std::collections::BTreeSet;
use std::fs::File;
use std::time::{Duration, SystemTime};

use melodico_core::events::{Audience, Event};

use super::{COVERS_DIR, save, scan_ended, sweep};

#[test]
fn a_cover_is_saved_under_its_hash() {
    let dir = tempfile::tempdir().unwrap();
    let cover = save(&dir.path().join(COVERS_DIR), b"jpeg").unwrap();
    assert_eq!(cover.reference, format!("{}.jpg", cover.hash));
    let path = dir.path().join(COVERS_DIR).join(&cover.reference);
    assert_eq!(std::fs::read(path).unwrap(), b"jpeg");
    // The same image again: the same file.
    assert_eq!(save(&dir.path().join(COVERS_DIR), b"jpeg").unwrap(), cover);
}

#[test]
fn the_sweep_removes_old_files_no_playlist_uses() {
    let dir = tempfile::tempdir().unwrap();
    let old = SystemTime::now() - Duration::from_secs(3600);
    for (name, age) in [
        ("used.jpg", Some(old)),
        ("unused.jpg", Some(old)),
        ("young.jpg", None),
    ] {
        let file = File::create(dir.path().join(name)).unwrap();
        if let Some(time) = age {
            file.set_modified(time).unwrap();
        }
    }
    let used = BTreeSet::from(["used.jpg".to_owned()]);
    sweep(dir.path(), &used).unwrap();
    let mut left: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["used.jpg", "young.jpg"]);
    // A folder not made yet is no error.
    sweep(&dir.path().join("none"), &used).unwrap();
}

#[test]
fn only_the_end_of_a_scan_asks_for_every_collage() {
    let event = |name, data: &str| Event {
        name,
        data: data.into(),
        audience: Audience::All,
    };
    assert!(scan_ended(&event(
        "job.finished",
        r#"{"kind":"scan","state":"done"}"#
    )));
    assert!(!scan_ended(&event("job.finished", r#"{"kind":"backup"}"#)));
    assert!(!scan_ended(&event("job.progress", r#"{"kind":"scan"}"#)));
}

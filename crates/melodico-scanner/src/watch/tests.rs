use std::fs;
use std::path::Path;

use notify::event::{CreateKind, EventKind, Flag, ModifyKind, RemoveKind, RenameMode};

use super::{Event, folder_of, is_gone};

#[test]
fn an_unmounted_deleted_or_moved_library_folder_is_gone() {
    let root = Path::new("/music");
    let gone = |kind, path: &str| is_gone(root, &Event::new(kind).add_path(path.into()));
    // An unmount comes as the removal of each folder of the disk.
    assert!(gone(EventKind::Remove(RemoveKind::Other), "/music"));
    assert!(gone(EventKind::Remove(RemoveKind::Folder), "/music"));
    let moved = EventKind::Modify(ModifyKind::Name(RenameMode::From));
    assert!(gone(moved, "/music"));
    assert!(!gone(moved, "/music/A"));
    assert!(!gone(EventKind::Remove(RemoveKind::Folder), "/music/A"));
    assert!(!gone(EventKind::Create(CreateKind::Folder), "/music"));
    // Events that did not fit in the queue of the system.
    let lost = Event::new(EventKind::Other).set_flag(Flag::Rescan);
    assert!(is_gone(root, &lost));
}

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
    // A removed document still belongs to the album. Never queue temporary writes.
    assert_eq!(folder("C/melodico.json").as_deref(), Some("C"));
    assert_eq!(folder("C/.melodico-123.tmp"), None);
    assert_eq!(folder("C/melodico.json.tmp"), None);
    assert_eq!(folder("C/melodico.json.123.tmp"), None);
    let artist = ".melodico/artists/41e5cbaa-7032-48f6-85d5-de37d3816ecd";
    for leaf in ["artist.json", "artist.jpg"] {
        assert_eq!(folder(&format!("{artist}/{leaf}")).as_deref(), Some(artist));
    }
    for leaf in ["other.jpg", "file.flac", ".melodico-123.tmp/new"] {
        assert_eq!(folder(&format!("{artist}/{leaf}")), None);
    }
    assert_eq!(folder(".melodico/artists/not-an-id/artist.json"), None);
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

#[tokio::test]
async fn a_failed_watch_is_retried_on_the_same_folder_only_until_it_works() {
    use melodico_core::db::testing::temp_db;
    use melodico_core::events::Events;
    use melodico_core::jobs::Jobs;

    use super::{State, Status, Watcher};

    let (_data, db) = temp_db().await;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    fs::write(root.join("track.flac"), []).unwrap();
    let events = Events::default();
    let work = crate::job::job(db.clone(), events.clone(), Some(root.clone()));
    let jobs = Jobs::new(db, events, [(crate::KIND, work)]).await.unwrap();
    let status = Status::default();
    let mut watcher = Watcher::start(root, jobs, status.clone()).await.unwrap();
    assert_eq!(status.get(), State::Running);

    // State left by a failed installation. The directory has the same device and inode.
    watcher.watches = None;
    status.set(State::Failed);
    assert!(watcher.look().await.unwrap(), "scan the folder on recovery");
    assert_eq!(status.get(), State::Running);
    assert!(watcher.watches.is_some());
    assert!(!watcher.look().await.unwrap(), "keep the healthy watches");
}

#[test]
fn explicit_access_checks_do_not_queue_music_or_audiobook_scans() {
    let area = tempfile::tempdir().unwrap();
    let root = area.path();
    for dir in [root.to_owned(), root.join("album")] {
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(".melodico-access-0123456789abcdef.tmp");
        fs::write(&file, b"ok").unwrap();
        assert_eq!(folder_of(root, &file), None);
        assert_eq!(super::audiobook_folder_of(root, &file), None);
        fs::remove_file(&file).unwrap();
        assert_eq!(folder_of(root, &file), None);
        assert_eq!(super::audiobook_folder_of(root, &file), None);
    }
}

#[test]
fn anonymous_probe_writes_do_not_trigger_scans_or_hide_real_changes() {
    let path = Path::new("Album/#123");
    let write = Event::new(EventKind::Modify(ModifyKind::Data(
        notify::event::DataChange::Any,
    )));
    assert!(super::anonymous_write(&write, path));
    assert!(!super::anonymous_write(
        &write,
        Path::new("Album/#123.flac")
    ));
    let remove = Event::new(EventKind::Remove(RemoveKind::Folder));
    assert!(!super::anonymous_write(&remove, path));
}

#[test]
fn book_artwork_changes_and_deletions_scan_the_containing_folder() {
    let area = tempfile::tempdir().unwrap();
    let root = area.path();
    let folder = root.join("Book");
    fs::create_dir(&folder).unwrap();
    for name in ["custom.jpg", "custom.JPEG", "custom.webp", "second.png"] {
        let path = folder.join(name);
        fs::write(&path, b"image").unwrap();
        assert_eq!(
            super::audiobook_folder_of(root, &path).as_deref(),
            Some("Book")
        );
        fs::remove_file(&path).unwrap();
        assert_eq!(
            super::audiobook_folder_of(root, &path).as_deref(),
            Some("Book")
        );
    }
    assert_eq!(
        super::audiobook_folder_of(root, &folder.join(".melodico-stage/custom.jpg")),
        None
    );
}

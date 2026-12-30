//! The file watcher.

mod common;

use std::time::{Duration, Instant};

use common::{Lib, tags};
use melodico_core::jobs::Jobs;
use melodico_scanner::watch::{self, State, Status, Watcher};
use melodico_scanner::{KIND, job};
use tokio::sync::oneshot;

async fn jobs(lib: &Lib) -> Jobs {
    let work = job::job(lib.db.clone(), lib.events.clone(), Some(lib.root.clone()));
    Jobs::new(lib.db.clone(), lib.events.clone(), [(KIND, work)])
        .await
        .unwrap()
}

/// Waits until `status` is `state`: within one look at the folder.
async fn becomes(status: &Status, state: State) {
    let started = Instant::now();
    while status.get() != state {
        let now = status.get();
        assert!(started.elapsed() < Duration::from_secs(15), "still {now:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Waits until a scan of the watcher makes `sql` count `n`.
async fn counts(lib: &Lib, sql: &'static str, n: i64) {
    let started = Instant::now();
    while lib.count(sql).await != n {
        assert!(started.elapsed() < Duration::from_secs(15), "no scan");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn an_album_added_to_the_watched_folder_appears_within_5_seconds() {
    let lib = Lib::new().await;
    std::fs::create_dir_all(&lib.root).unwrap();
    let watcher = Watcher::start(lib.root.clone(), jobs(&lib).await, Status::default())
        .await
        .unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    let watching = tokio::spawn(watcher.run(async {
        let _ = stopped.await;
    }));
    let added = Instant::now();
    lib.add("Neve/01.flac", 440, 1, &tags("Uno", "Lena Varo", "Neve"));
    lib.add("Neve/02.flac", 550, 1, &tags("Due", "Lena Varo", "Neve"));
    while lib.count("SELECT count(*) FROM tracks").await < 2 {
        assert!(
            added.elapsed() < Duration::from_secs(5),
            "no album after 5 s"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let albums = "SELECT count(*) FROM albums WHERE title = 'Neve'";
    assert_eq!(lib.count(albums).await, 1);
    let watcher_scans = "SELECT count(*) FROM jobs WHERE triggered_by = 'watcher'";
    assert!(lib.count(watcher_scans).await >= 1);
    stop.send(()).unwrap();
    watching.await.unwrap();
}

#[tokio::test]
async fn the_setting_turns_the_watcher_off() {
    let lib = Lib::new().await;
    lib.exec("INSERT INTO settings (key, value) VALUES ('scan.watch', 'false')")
        .await;
    let status = Status::default();
    let watching = watch::run(
        lib.db.clone(),
        jobs(&lib).await,
        lib.root.clone(),
        status.clone(),
        std::future::pending(),
    );
    tokio::time::timeout(Duration::from_secs(1), watching)
        .await
        .expect("no watcher");
    assert_eq!(status.get(), State::Off);
}

/// A rename stands for the disk of the folder that is mounted and unmounted: the same folder goes and
/// comes back at its path.
#[tokio::test]
async fn a_music_folder_that_comes_back_is_watched_again() {
    let lib = Lib::new().await;
    lib.add("A/01.flac", 440, 1, &tags("Uno", "Lena Varo", "A"));
    let disk = lib.root.with_file_name("disk");
    let mount = || std::fs::rename(&disk, &lib.root).unwrap();
    let unmount = || std::fs::rename(&lib.root, &disk).unwrap();
    unmount();
    let status = Status::default();
    let (stop, stopped) = oneshot::channel::<()>();
    let watching = tokio::spawn(watch::run(
        lib.db.clone(),
        jobs(&lib).await,
        lib.root.clone(),
        status.clone(),
        async {
            let _ = stopped.await;
        },
    ));
    let tracks = "SELECT count(*) FROM tracks WHERE missing_since IS NULL";
    becomes(&status, State::Waiting).await;
    mount();
    becomes(&status, State::Running).await;
    // The scan finds what came with the disk, then the new file.
    counts(&lib, tracks, 1).await;
    lib.add("B/01.flac", 550, 1, &tags("Due", "Lena Varo", "B"));
    counts(&lib, tracks, 2).await;

    unmount();
    // The mount point is there, empty.
    std::fs::create_dir(&lib.root).unwrap();
    becomes(&status, State::Waiting).await;
    std::fs::remove_dir(&lib.root).unwrap();
    mount();
    becomes(&status, State::Running).await;
    lib.add("C/01.flac", 660, 1, &tags("Tre", "Lena Varo", "C"));
    counts(&lib, tracks, 3).await;
    stop.send(()).unwrap();
    watching.await.unwrap();
}

#[tokio::test]
async fn an_audiobook_folder_that_comes_after_the_start_is_watched() {
    let lib = Lib::new().await;
    let books = Some((lib.root.clone(), "ffprobe".into()));
    let work = job::with_audiobooks(lib.db.clone(), lib.events.clone(), None, books);
    let jobs = Jobs::new(lib.db.clone(), lib.events.clone(), [(KIND, work)])
        .await
        .unwrap();
    let stop = std::future::pending();
    let watching = watch::run_audiobooks(lib.db.clone(), jobs, lib.root.clone(), stop);
    let watching = tokio::spawn(watching);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let books = "SELECT count(*) FROM audiobooks";
    lib.add("One/01.flac", 440, 1, &tags("Uno", "Lena Varo", "One"));
    counts(&lib, books, 1).await;
    lib.add("Two/01.flac", 550, 1, &tags("Due", "Lena Varo", "Two"));
    counts(&lib, books, 2).await;
    watching.abort();
}

#[tokio::test]
async fn an_empty_music_folder_waits_for_its_first_file() {
    let lib = Lib::new().await;
    std::fs::create_dir_all(&lib.root).unwrap();
    let status = Status::default();
    assert_eq!(status.get(), State::Starting);
    let watcher = Watcher::start(lib.root.clone(), jobs(&lib).await, status.clone())
        .await
        .unwrap();
    assert_eq!(status.get(), State::Waiting);
    let watching = tokio::spawn(watcher.run(std::future::pending()));
    lib.add("A/01.flac", 440, 1, &tags("Uno", "Lena Varo", "A"));
    counts(&lib, "SELECT count(*) FROM tracks", 1).await;
    becomes(&status, State::Running).await;
    watching.abort();
}

#[tokio::test]
async fn removing_only_the_watched_cover_updates_its_album_without_walking_tracks() {
    let lib = Lib::new().await;
    lib.add("B/01.flac", 440, 1, &tags("Uno", "X", "B"));
    let image = lib.path("B/FrOnT.PNG");
    synthlib::image::write("#20a020", &image).unwrap();
    lib.scan().await;
    let covered = "SELECT count(*) FROM albums WHERE cover_source = 'folder'";
    assert_eq!(lib.count(covered).await, 1);

    let watcher = Watcher::start(lib.root.clone(), jobs(&lib).await, Status::default())
        .await
        .unwrap();
    let mut events = lib.events.subscribe();
    std::fs::remove_file(image).unwrap();
    let finished = async { while events.recv().await.unwrap().name != "job.finished" {} };
    let error = tokio::time::timeout(Duration::from_secs(10), watcher.run(finished))
        .await
        .expect("watcher did not finish the scan");
    assert!(error.is_none());
    let last = melodico_scanner::job::state(&lib.db)
        .await
        .unwrap()
        .last
        .unwrap();
    assert_eq!(last.state, "done");
    assert_eq!(last.counters["files"], 0);
    let empty = "SELECT count(*) FROM albums WHERE cover_source = 'none' AND cover_hash IS NULL";
    assert_eq!(lib.count(empty).await, 1);
}

#[tokio::test]
async fn a_watched_document_is_imported_and_its_removal_is_reported() {
    let lib = Lib::new().await;
    lib.add("Set/song.flac", 440, 1, &tags("Title", "Artist", "Record"));
    lib.scan().await;
    let watcher = Watcher::start(lib.root.clone(), jobs(&lib).await, Status::default())
        .await
        .unwrap();
    let watching = tokio::spawn(watcher.run(std::future::pending()));
    let file = lib.path("Set/melodico.json");
    let temporary = lib.path("Set/.melodico-1.tmp");
    std::fs::write(&temporary,
        r#"{"type":"album","format":"melodico","schemaVersion":1,"album":{"year":{"value":1985,"source":"manual"}}}"#
    ).unwrap();
    std::fs::rename(temporary, &file).unwrap();
    counts(&lib, "SELECT COUNT(*) FROM albums WHERE year=1985", 1).await;
    std::fs::remove_file(file).unwrap();
    counts(
        &lib,
        "SELECT COUNT(*) FROM album_documents WHERE json_extract(state,'$.issue')='missing'",
        1,
    )
    .await;
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM albums WHERE year=1985")
            .await,
        1
    );
    watching.abort();
}

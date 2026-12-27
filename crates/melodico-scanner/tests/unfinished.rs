//! Scans that stop, or cannot read every file, lose no album and no track that is back: a later full
//! scan finishes their work.

mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use common::{Lib, tags, wrong_counts};
use melodico_core::jobs::Progress;
use melodico_scanner::progress::Observer;
use melodico_scanner::{Report, ScanError, Scope, scan_with};

async fn scan(lib: &Lib, scope: Scope, observer: &dyn Observer) -> Result<Report, ScanError> {
    scan_with(&lib.db, &lib.events, &lib.root, &scope, None, observer).await
}

fn partial(folders: &[&str]) -> Scope {
    Scope::partial(folders.iter().map(|f| (*f).to_owned()))
}

/// Stops the scan before its first batch, once it knows which tracks moved.
#[derive(Default)]
struct BeforeTheBatches(AtomicBool);

impl Observer for BeforeTheBatches {
    fn report(&self, progress: Progress) {
        if progress.counters["tracks_changed"] > 0 {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    fn cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Moves a folder from one path to the other before the first batch, once the scan knows which
/// tracks moved: it can no longer read them.
struct TakesAway(PathBuf, PathBuf);

impl Observer for TakesAway {
    fn report(&self, progress: Progress) {
        if progress.counters["tracks_changed"] > 0 {
            // Fails from the second report on: the folder is away already.
            fs::rename(&self.0, &self.1).ok();
        }
    }

    fn cancelled(&self) -> bool {
        false
    }
}

/// An imported album, two of whose three tracks are now in `Neve (2020)`, and another album.
async fn moved_album() -> Lib {
    let lib = Lib::new().await;
    for (n, path) in (0..).zip(["Neve/1.flac", "Neve/2.flac", "Neve/3.flac", "Alba/1.flac"]) {
        let (album, _) = path.split_once('/').unwrap();
        let title = format!("Song {n}");
        lib.add(path, 330 + 110 * n, 1, &tags(&title, "Lena Varo", album));
    }
    lib.scan().await;
    lib.exec("UPDATE albums SET deezer_album_id = 7 WHERE title = 'Neve'")
        .await;
    lib.rename("Neve/1.flac", "Neve (2020)/1.flac");
    lib.rename("Neve/2.flac", "Neve (2020)/2.flac");
    lib
}

/// The imported album has its new folder and the two tracks that moved, and the third track an album
/// of its own.
async fn album_is_whole(lib: &Lib) {
    let imported = "SELECT count(*) FROM tracks t JOIN albums a ON a.id = t.album_id
                    JOIN folders f ON f.id = a.folder_id
                    WHERE a.deezer_album_id = 7 AND f.path = 'Neve (2020)'";
    assert_eq!(lib.count(imported).await, 2);
    assert_eq!(lib.count("SELECT count(*) FROM albums").await, 3);
    assert_eq!(wrong_counts(lib).await, 0);
}

/// Another album moves in a partial scan.
async fn another_album_moves(lib: &Lib) {
    lib.rename("Alba", "Alba (2021)");
    let report = scan(lib, partial(&["Alba", "Alba (2021)"]), &()).await;
    assert_eq!(report.unwrap().moved, 1);
}

#[tokio::test]
async fn a_scan_stopped_after_an_album_moved_keeps_the_album() {
    let lib = moved_album().await;
    let scanned = scan(&lib, Scope::Full, &BeforeTheBatches::default()).await;
    assert!(matches!(scanned, Err(ScanError::Cancelled)), "{scanned:?}");
    album_is_whole(&lib).await;
    another_album_moves(&lib).await;
    album_is_whole(&lib).await;
    // The next full scan writes the moved tracks into the same album.
    let report = lib.scan().await;
    assert_eq!((report.moved, report.added), (2, 0));
    album_is_whole(&lib).await;
}

#[tokio::test]
async fn a_scan_that_cannot_read_an_album_that_moved_keeps_the_album() {
    let lib = moved_album().await;
    let observer = TakesAway(lib.path("Neve (2020)"), lib.path("../away"));
    let report = scan(&lib, Scope::Full, &observer).await.unwrap();
    assert_eq!((report.moved, report.failed), (2, 2));
    album_is_whole(&lib).await;
    another_album_moves(&lib).await;
    album_is_whole(&lib).await;
    lib.rename("../away", "Neve (2020)");
    let report = lib.scan().await;
    assert_eq!((report.moved, report.added), (2, 0));
    album_is_whole(&lib).await;
}

/// A library whose first track, rated and played, has been missing for longer than it is kept.
/// Its file is at `../away.flac`. The id of the track.
async fn long_missing(lib: &Lib) -> i64 {
    for n in 1..=4 {
        let (path, title) = (format!("A/{n:02}.flac"), format!("Song {n}"));
        lib.add(&path, 330 + 110 * n, 1, &tags(&title, "Lena Varo", "Neve"));
    }
    lib.scan().await;
    lib.exec(
        "INSERT INTO users (id, username, display_name) VALUES (1, 'ada', 'Ada');
         INSERT INTO ratings (user_id, kind, ref_id, rating) SELECT 1, 'track', id, 5 FROM tracks;
         INSERT INTO plays (user_id, track_id, played_at, source) SELECT 1, id, 100, 'web' FROM tracks;",
    )
    .await;
    lib.rename("A/01.flac", "../away.flac");
    assert_eq!(lib.scan().await.missing, 1);
    lib.exec("UPDATE tracks SET missing_since = 1 WHERE missing_since IS NOT NULL")
        .await;
    lib.id("A/01.flac").await
}

/// A partial scan of another folder deletes nothing, and the next full scan brings the track `id`
/// back at `path` with its rating and its play.
async fn returns(lib: &Lib, id: i64, path: &str) {
    scan(lib, partial(&["B"]), &()).await.unwrap();
    let report = lib.scan().await;
    let found = report.changed + report.moved;
    assert_eq!((found, report.added, report.removed), (1, 0, 0));
    assert_eq!(lib.id(path).await, id);
    let whole = "SELECT count(*) FROM tracks t
                 JOIN ratings r ON r.kind = 'track' AND r.ref_id = t.id
                 JOIN plays p ON p.track_id = t.id WHERE t.missing_since IS NULL";
    assert_eq!(lib.count(whole).await, 4);
}

#[tokio::test]
async fn a_returned_track_outlives_a_scan_stopped_before_writing_it() {
    let lib = Lib::new().await;
    let id = long_missing(&lib).await;
    lib.rename("../away.flac", "A/01.flac");
    let scanned = scan(&lib, Scope::Full, &BeforeTheBatches::default()).await;
    assert!(matches!(scanned, Err(ScanError::Cancelled)), "{scanned:?}");
    returns(&lib, id, "A/01.flac").await;
}

#[tokio::test]
async fn a_returned_track_outlives_a_scan_that_cannot_read_it() {
    let lib = Lib::new().await;
    let id = long_missing(&lib).await;
    fs::write(lib.path("A/01.flac"), b"half a file").unwrap();
    assert_eq!(lib.scan().await.failed, 1);
    lib.rename("../away.flac", "A/01.flac");
    returns(&lib, id, "A/01.flac").await;
}

#[tokio::test]
async fn a_returned_track_outlives_a_scan_that_cannot_reach_it() {
    // Under a new name the scan does not know which track it is.
    for path in ["A/01.flac", "A/1.flac"] {
        let lib = Lib::new().await;
        let id = long_missing(&lib).await;
        symlink("gone.flac", lib.path(path)).unwrap();
        assert_eq!(lib.scan().await.failed, 1);
        lib.rename("../away.flac", path);
        returns(&lib, id, path).await;
    }
}

#[tokio::test]
async fn a_returned_track_outlives_a_scan_that_cannot_read_its_new_name() {
    let lib = Lib::new().await;
    let id = long_missing(&lib).await;
    // It opens, and cannot be read: the scan does not know which track it is.
    symlink("/proc/self/mem", lib.path("A/1.flac")).unwrap();
    assert_eq!(lib.scan().await.failed, 1);
    lib.rename("../away.flac", "A/1.flac");
    returns(&lib, id, "A/1.flac").await;
}

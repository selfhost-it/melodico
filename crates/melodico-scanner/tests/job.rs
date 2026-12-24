//! The job `scan`: counters, progress, a stop between batches, partial scans.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::{Lib, tags};
use melodico_core::jobs::{Jobs, Progress, Trigger};
use melodico_scanner::progress::Observer;
use melodico_scanner::{BATCH, KIND, ScanError, Scope, scan_with};
use serde_json::{Value, json};

/// The jobs, with the scan of `lib`.
async fn jobs(lib: &Lib) -> Jobs {
    let work =
        melodico_scanner::job::job(lib.db.clone(), lib.events.clone(), Some(lib.root.clone()));
    Jobs::new(lib.db.clone(), lib.events.clone(), [(KIND, work)])
        .await
        .unwrap()
}

/// The state, progress and counters of the job `id` once it has ended.
async fn ended(lib: &Lib, id: i64) -> (String, i64, Value) {
    for _ in 0..1000 {
        let (state, progress, counters): (String, i64, String) =
            sqlx::query_as("SELECT state, progress, counters FROM jobs WHERE id = ?")
                .bind(id)
                .fetch_one(lib.db.read())
                .await
                .unwrap();
        if state != "running" {
            return (state, progress, serde_json::from_str(&counters).unwrap());
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("scan {id} still running");
}

/// Albums and artists whose counts differ from their present tracks.
async fn wrong_counts(lib: &Lib) -> i64 {
    lib.count(
        "SELECT (SELECT count(*) FROM albums a WHERE a.track_count <>
                    (SELECT count(*) FROM tracks t
                     WHERE t.album_id = a.id AND t.missing_since IS NULL))
              + (SELECT count(*) FROM artists r WHERE r.track_count <>
                    (SELECT count(*) FROM track_artists l JOIN tracks t ON t.id = l.track_id
                     WHERE l.artist_id = r.id AND l.role = 'primary' AND t.missing_since IS NULL))",
    )
    .await
}

#[tokio::test]
async fn a_scan_job_counts_what_it_found() {
    let lib = Lib::new().await;
    for (n, path) in ["A/01.flac", "A/02.flac", "B/01.flac"].iter().enumerate() {
        let title = format!("Song {n}");
        lib.add(path, 440, 1, &tags(&title, "Lena Varo", "Neve"));
    }
    let jobs = jobs(&lib).await;
    let id = jobs.start(KIND, Trigger::User(1)).await.unwrap();
    let (state, progress, counters) = ended(&lib, id).await;
    assert_eq!((state.as_str(), progress), ("done", 100));
    assert_eq!(
        counters,
        json!({"files": 3, "files_done": 3, "albums_added": 2, "tracks_added": 3,
               "tracks_changed": 0, "tracks_removed": 0})
    );
    let status = melodico_scanner::job::state(&lib.db).await.unwrap();
    assert!(status.running.is_none());
    let last = status.last.unwrap();
    assert_eq!(
        (last.id, last.partial, last.state.as_str()),
        (id, false, "done")
    );
    assert_eq!(last.counters["albums_added"], 2);

    // The watcher scans some folders: only their files are counted.
    lib.add("C/01.flac", 440, 1, &tags("Song", "Lena Varo", "Neve"));
    let folders = json!({"folders": ["C"]});
    let id = jobs
        .start_with(KIND, Trigger::Watcher, folders)
        .await
        .unwrap();
    let (state, _, counters) = ended(&lib, id).await;
    assert_eq!(state, "done");
    assert_eq!(
        (counters["files"].clone(), counters["albums_added"].clone()),
        (json!(1), json!(1))
    );
    let last = melodico_scanner::job::state(&lib.db)
        .await
        .unwrap()
        .last
        .unwrap();
    assert!(last.partial);
}

#[tokio::test]
async fn a_scan_without_a_music_folder_fails() {
    let lib = Lib::new().await;
    let work = melodico_scanner::job::job(lib.db.clone(), lib.events.clone(), None);
    let jobs = Jobs::new(lib.db.clone(), lib.events.clone(), [(KIND, work)])
        .await
        .unwrap();
    let id = jobs.start(KIND, Trigger::Schedule).await.unwrap();
    assert_eq!(ended(&lib, id).await.0, "failed");
}

/// Stops the scan once the first batch is written.
#[derive(Default)]
struct AfterFirstBatch(AtomicBool);

impl Observer for AfterFirstBatch {
    fn report(&self, progress: Progress) {
        if progress.counters["tracks_added"] > 0 {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    fn cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[tokio::test]
async fn a_scan_stopped_between_batches_leaves_the_library_whole() {
    let lib = Lib::new().await;
    lib.add("A/000.flac", 440, 1, &tags("Song", "Lena Varo", "Neve"));
    let total = BATCH + 100;
    for n in 1..total {
        let folder = ["A", "B", "C"][n % 3];
        let to = lib.path(&format!("{folder}/{n:03}.flac"));
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(lib.path("A/000.flac"), to).unwrap();
    }
    let stop = AfterFirstBatch::default();
    let scanned = scan_with(&lib.db, &lib.events, &lib.root, &Scope::Full, None, &stop).await;
    assert!(matches!(scanned, Err(ScanError::Cancelled)), "{scanned:?}");
    let tracks = lib.count("SELECT count(*) FROM tracks").await;
    assert_eq!(tracks, i64::try_from(BATCH).unwrap());
    assert_eq!(wrong_counts(&lib).await, 0);
    // The next scan goes on from there.
    let report = lib.scan().await;
    assert_eq!(report.added, total - BATCH);
    assert_eq!(report.unchanged, BATCH);
    assert_eq!(
        lib.count("SELECT count(*) FROM tracks").await,
        i64::try_from(total).unwrap()
    );
    assert_eq!(wrong_counts(&lib).await, 0);
}

#[tokio::test]
async fn a_scan_stopped_before_its_covers_leaves_them_to_the_next() {
    let lib = Lib::new().await;
    lib.add("A/01.flac", 440, 1, &tags("Song", "Lena Varo", "Neve"));
    synthlib::image::write("#20a020", &lib.path("A/cover.png")).unwrap();
    let stop = AfterFirstBatch::default();
    let scanned = scan_with(&lib.db, &lib.events, &lib.root, &Scope::Full, None, &stop).await;
    assert!(matches!(scanned, Err(ScanError::Cancelled)), "{scanned:?}");
    let chosen = "SELECT count(*) FROM albums WHERE cover_source = 'folder'
                  AND json_extract(file_values, '$.cover_stamp') IS NOT NULL";
    assert_eq!(lib.count(chosen).await, 0);
    lib.scan().await;
    assert_eq!(lib.count(chosen).await, 1);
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

#[tokio::test]
async fn a_scan_stopped_after_an_album_moved_keeps_the_album() {
    let lib = Lib::new().await;
    for n in 1..=2 {
        let title = format!("Song {n}");
        lib.add(
            &format!("Lena Varo/Neve/{n:02}.flac"),
            330 + 110 * n,
            1,
            &tags(&title, "Lena Varo", "Neve"),
        );
    }
    lib.scan().await;
    lib.exec("UPDATE albums SET deezer_album_id = 7").await;
    lib.rename("Lena Varo/Neve", "Lena Varo/Neve (2020)");
    let stop = BeforeTheBatches::default();
    let scanned = scan_with(&lib.db, &lib.events, &lib.root, &Scope::Full, None, &stop).await;
    assert!(matches!(scanned, Err(ScanError::Cancelled)), "{scanned:?}");
    let in_album = "SELECT count(*) FROM tracks t JOIN albums a ON a.id = t.album_id
                    WHERE a.deezer_album_id = 7";
    assert_eq!(lib.count("SELECT count(*) FROM albums").await, 1);
    assert_eq!(lib.count(in_album).await, 2);
    assert_eq!(wrong_counts(&lib).await, 0);
    // The next scan writes the moved tracks into the same album.
    let report = lib.scan().await;
    assert_eq!((report.moved, report.added), (2, 0));
    assert_eq!(lib.count("SELECT count(*) FROM albums").await, 1);
    assert_eq!(lib.count(in_album).await, 2);
    let moved = "SELECT count(*) FROM albums a JOIN folders f ON f.id = a.folder_id
                 WHERE f.path = 'Lena Varo/Neve (2020)'";
    assert_eq!(lib.count(moved).await, 1);
    assert_eq!(wrong_counts(&lib).await, 0);
}

#[tokio::test]
async fn a_partial_scan_touches_only_its_folders() {
    let lib = Lib::new().await;
    for folder in ["A", "B", "D", "E", "F"] {
        lib.add(
            &format!("{folder}/01.flac"),
            440,
            1,
            &tags(folder, "Lena Varo", folder),
        );
    }
    lib.scan().await;
    std::fs::remove_file(lib.path("A/01.flac")).unwrap();
    lib.add("C/01.flac", 550, 1, &tags("C", "Lena Varo", "C"));
    let partial = |folders: &[&str]| Scope::partial(folders.iter().map(|f| (*f).to_owned()));

    let report = scan_with(&lib.db, &lib.events, &lib.root, &partial(&["C"]), None, &())
        .await
        .unwrap();
    assert_eq!((report.added, report.missing), (1, 0));
    let missing = "SELECT count(*) FROM tracks WHERE missing_since IS NOT NULL";
    assert_eq!(lib.count(missing).await, 0, "A is outside the scope");

    let report = scan_with(&lib.db, &lib.events, &lib.root, &partial(&["A"]), None, &())
        .await
        .unwrap();
    assert_eq!((report.added, report.missing), (0, 1));
    assert_eq!(lib.count(missing).await, 1);
    assert_eq!(wrong_counts(&lib).await, 0);
}

#[tokio::test]
async fn retrying_a_cancelled_disc_scan_revisits_the_parent_cover_only() {
    let lib = Lib::new().await;
    let song = tags("Song", "Lena Varo", "Neve");
    lib.add("A/CD1/02.flac", 440, 1, &song);
    lib.add("A/CD2/01.flac", 550, 1, &song);
    lib.scan().await;

    // A new first track supplies the cover. The second disc must not be walked.
    lib.add("A/CD1/01.flac", 660, 1, &song);
    let first = lib.path("A/CD1/01.flac");
    let jpeg = synthlib::image::jpeg("#20a020", &first).unwrap();
    synthlib::tags::write(&first, &song, Some(jpeg)).unwrap();
    lib.add("A/CD2/02.flac", 770, 1, &song);
    let scope = Scope::partial(["A/CD1".to_owned()]);
    let stop = AfterFirstBatch::default();
    let scanned = scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &stop).await;
    assert!(matches!(scanned, Err(ScanError::Cancelled)), "{scanned:?}");
    let pending = "SELECT count(*) FROM albums WHERE cover_source = 'none'
                   AND json_extract(file_values, '$.cover_stamp') IS NULL";
    assert_eq!(lib.count(pending).await, 1);

    let report = scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
        .await
        .unwrap();
    assert_eq!((report.unchanged, report.added, report.changed), (2, 0, 0));
    let resumed = "SELECT count(*) FROM albums WHERE cover_source = 'embedded'
                   AND cover_ref = 'A/CD1/01.flac' AND cover_hash IS NOT NULL
                   AND json_extract(file_values, '$.cover_stamp') = 'none'";
    assert_eq!(lib.count(resumed).await, 1);
}

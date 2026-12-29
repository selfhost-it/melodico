//! The job `scan`: counters, progress, a stop between batches, partial scans.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::{Lib, tags, wrong_counts};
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

#[tokio::test]
async fn a_scan_that_fails_on_the_audiobooks_still_tells_that_the_music_is_there() {
    let lib = Lib::new().await;
    lib.add("A/01.flac", 440, 1, &tags("Song", "Lena Varo", "Neve"));
    let books = Some((lib.path("../books"), "ffprobe".into()));
    let work = melodico_scanner::job::with_audiobooks(
        lib.db.clone(),
        lib.events.clone(),
        Some(lib.root.clone()),
        books,
    );
    let jobs = Jobs::new(lib.db.clone(), lib.events.clone(), [(KIND, work)])
        .await
        .unwrap();
    let mut events = lib.events.subscribe();
    let id = jobs.start(KIND, Trigger::User(1)).await.unwrap();
    assert_eq!(ended(&lib, id).await.0, "failed");
    let mut unmounted = Vec::new();
    while let Ok(event) = events.try_recv() {
        unmounted.extend(event.name.ends_with("mounted").then_some(event.name));
    }
    assert_eq!(unmounted, ["library.mounted", "audiobooks.unmounted"]);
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

#[tokio::test]
async fn the_last_full_refusal_survives_a_watcher_and_a_restart() {
    let lib = Lib::new().await;
    lib.add("A/01.flac", 440, 1, &tags("Song", "Lena Varo", "Neve"));
    lib.scan().await;
    std::fs::remove_file(lib.path("A/01.flac")).unwrap();
    let jobs = jobs(&lib).await;
    let full = jobs.start(KIND, Trigger::Schedule).await.unwrap();
    let (state, _, counters) = ended(&lib, full).await;
    assert_eq!(state, "failed");
    assert!(counters.get("music_refusal").is_none());
    lib.add("B/01.flac", 550, 1, &tags("Other", "Lena Varo", "Other"));
    let partial = jobs
        .start_with(KIND, Trigger::Watcher, json!({"folders": ["B"]}))
        .await
        .unwrap();
    assert_eq!(ended(&lib, partial).await.0, "done");
    jobs.stop(Duration::from_secs(1)).await;
    lib.db.close().await;

    let db = melodico_core::db::Db::open(lib.data_dir()).await.unwrap();
    let state = melodico_scanner::job::admin_state(&db).await.unwrap();
    assert_eq!(state.last.unwrap().id, partial);
    let run = state.last_full.unwrap();
    assert_eq!(run.id, full);
    assert!(run.finished_at.is_some());
    assert_eq!(
        json!(run.music_refusal),
        json!({"reason": "empty", "missing": 1, "known": 1})
    );
    db.close().await;
}

#[tokio::test]
async fn remounting_music_retires_only_the_music_warning() {
    use melodico_scanner::guard::Root;
    let lib = Lib::new().await;
    lib.add("A/01.flac", 440, 1, &tags("Song", "Lena Varo", "Neve"));
    lib.scan().await;
    let refusal = json!({"reason":"empty","known":1,"missing":1});
    let id = sqlx::query("INSERT INTO jobs(kind,state,triggered_by,scan_refusals) VALUES('scan','failed','schedule',?)")
        .bind(json!({"music":refusal,"audiobooks":refusal}).to_string())
        .execute(lib.db.write()).await.unwrap().last_insert_rowid();
    let jobs = jobs(&lib).await;
    let recheck = jobs
        .start_with(KIND, Trigger::Watcher, json!({"folders":[""]}))
        .await
        .unwrap();
    assert_eq!(ended(&lib, recheck).await.0, "done");
    let later = jobs
        .start_with(KIND, Trigger::Watcher, json!({"folders":["A"]}))
        .await
        .unwrap();
    assert_eq!(ended(&lib, later).await.0, "done");
    jobs.stop(Duration::from_secs(1)).await;
    let state = melodico_scanner::job::admin_state(&lib.db).await.unwrap();
    assert_eq!(state.music_checked, Some(recheck));
    assert!(state.confirmable(Root::Music, id).is_none());
    assert!(state.confirmable(Root::Audiobooks, id).is_some());
    assert_eq!(state.last_full.unwrap().id, id);
}

#[tokio::test]
async fn read_issues_remain_out_of_public_progress_and_finished_events() {
    let lib = Lib::new().await;
    std::fs::create_dir_all(lib.path("Private")).unwrap();
    std::fs::write(lib.path("Private/broken.flac"), b"invalid").unwrap();
    let mut events = lib.events.subscribe();
    let jobs = jobs(&lib).await;
    let id = jobs.start(KIND, Trigger::User(1)).await.unwrap();
    let (state, progress, counters) = ended(&lib, id).await;
    assert_eq!((state.as_str(), progress), ("done", 100));
    assert_eq!(
        counters,
        json!({"files":1,"files_done":1,"albums_added":0,"tracks_added":0,"tracks_changed":0,"tracks_removed":0})
    );
    assert_eq!(lib.count("SELECT count(*) FROM scan_issues").await, 1);
    let mut progress = false;
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let event = events.recv().await.unwrap();
            for hidden in [
                "Private",
                "broken.flac",
                "category",
                "phase",
                "failed",
                "scan_issues",
            ] {
                assert!(!event.data.contains(hidden), "{}", event.data);
            }
            progress |= event.name == "job.progress";
            if event.name == "job.finished" {
                break;
            }
        }
    })
    .await
    .unwrap();
    assert!(progress);
}

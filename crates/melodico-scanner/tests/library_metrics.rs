mod common;

use common::{Lib, tags};
use melodico_core::{jobs::Progress, metrics::metrics};
use melodico_scanner::{ScanError, Scope, progress::Observer, scan_with};

struct Stop;
impl Observer for Stop {
    fn report(&self, _: Progress) {}
    fn cancelled(&self) -> bool {
        true
    }
}

#[tokio::test]
async fn read_reuse_move_and_cancel_publish_distinct_samples() {
    let lib = Lib::new().await;
    metrics().observe_libraries(&lib.db).await;
    lib.add("One/x.flac", 300, 1, &tags("Private", "X", "One"));
    assert_eq!(lib.scan().await.added, 1);
    let partial = Scope::partial(["One".to_owned()]);
    let result = scan_with(&lib.db, &lib.events, &lib.root, &partial, None, &())
        .await
        .unwrap();
    assert_eq!(result.unchanged, 1);
    lib.rename("One/x.flac", "One/y.flac");
    assert_eq!(lib.scan().await.moved, 1);
    let cancelled = scan_with(&lib.db, &lib.events, &lib.root, &Scope::Full, None, &Stop).await;
    assert!(matches!(cancelled, Err(ScanError::Cancelled)));
    let saved = lib.root.with_extension("hidden");
    std::fs::rename(&lib.root, &saved).unwrap();
    assert!(matches!(lib.try_scan().await, Err(ScanError::Refused(_))));
    let blocked = metrics().render(&lib.db);
    assert!(blocked.contains(r#"library_access{library="music",state="unavailable"} 1"#));
    assert!(
        blocked.contains(r#"library_guard_stops_total{library="music",reason="unavailable"} 1"#)
    );
    assert!(blocked.contains(r#"library_items{kind="track"} 1"#));
    std::fs::rename(saved, &lib.root).unwrap();
    lib.scan().await;
    let exposition = metrics().render(&lib.db);
    for expected in [
        r#"library_scan_runs_total{library="music",result="ok"} 4"#,
        r#"library_scan_runs_total{library="music",result="cancelled"} 1"#,
        r#"library_scan_seconds_count{library="music",scope="partial"} 1"#,
        r#"scan_files_total{library="music",result="read"} 1"#,
        r#"scan_files_total{library="music",result="reused"} 2"#,
        r#"scan_files_total{library="music",result="updated"} 1"#,
        r#"library_items{kind="track"} 1"#,
        r#"library_access{library="music",state="accessible"} 1"#,
        r#"library_access{library="music",state="unavailable"} 0"#,
    ] {
        assert!(exposition.contains(expected), "missing {expected}");
    }
    assert!(!exposition.contains("Private"));
    verify_audiobook_files_and_work().await;
}

async fn verify_audiobook_files_and_work() {
    use melodico_core::jobs::Jobs;
    use melodico_scanner::{KIND, job};
    use std::time::Duration;

    let lib = Lib::new().await;
    lib.add("One/01.flac", 300, 1, &tags("Part 1", "X", "One"));
    lib.add("One/02.flac", 400, 1, &tags("Part 2", "X", "One"));
    let books = Some((lib.root.clone(), "ffprobe".into()));
    let work = job::with_audiobooks(lib.db.clone(), lib.events.clone(), None, books);
    let jobs = Jobs::new(lib.db.clone(), lib.events.clone(), [(KIND, work)])
        .await
        .unwrap();
    scan_books(&lib, &jobs, "done").await;
    let text = metrics().render(&lib.db);
    for expected in [
        r#"library_items{kind="audiobook"} 1"#,
        r#"library_items{kind="book_file"} 2"#,
        r#"scan_files_total{library="audiobook",result="read"} 2"#,
        r#"library_scan_runs_total{library="audiobook",result="ok"} 1"#,
    ] {
        assert!(text.contains(expected), "missing {expected}");
    }

    let saved = lib.root.with_extension("hidden");
    std::fs::rename(&lib.root, &saved).unwrap();
    std::fs::create_dir(&lib.root).unwrap();
    scan_books(&lib, &jobs, "failed").await;
    melodico_scanner::guard::confirm_audiobook_removal(&lib.db)
        .await
        .unwrap();
    scan_books(&lib, &jobs, "done").await;
    let empty = metrics().render(&lib.db);
    assert!(empty.contains(r#"library_items{kind="audiobook"} 0"#));
    assert!(empty.contains(r#"library_access{library="audiobook",state="empty"} 1"#));
    std::fs::remove_dir(&lib.root).unwrap();
    std::fs::rename(&saved, &lib.root).unwrap();
    scan_books(&lib, &jobs, "done").await;
    let back = metrics().render(&lib.db);
    assert!(back.contains(r#"library_access{library="audiobook",state="accessible"} 1"#));
    assert!(back.contains(r#"library_items{kind="book_file"} 2"#));
    jobs.stop(Duration::from_secs(2)).await;
}

async fn scan_books(lib: &Lib, jobs: &melodico_core::jobs::Jobs, expected: &str) {
    use melodico_core::jobs::Trigger;
    use melodico_scanner::KIND;
    use std::time::Duration;
    let id = jobs.start(KIND, Trigger::Schedule).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let state: String = sqlx::query_scalar("SELECT state FROM jobs WHERE id=?")
                .bind(id)
                .fetch_one(lib.db.read())
                .await
                .unwrap();
            if state != "running" {
                assert_eq!(state, expected);
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

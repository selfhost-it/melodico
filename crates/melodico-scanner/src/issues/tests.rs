use super::*;
use crate::{plan, walk};
use melodico_core::library::health::HealthQuery;
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;

#[test]
fn skipped_names_differ_from_read_failures_even_without_a_path() {
    let dir = tempfile::tempdir().unwrap();
    let bad = OsStr::from_bytes(b"bad \xff.flac");
    std::fs::write(dir.path().join(bad), b"x").unwrap();
    let result = walk::walk(dir.path());
    assert_eq!(result.unreadable, Vec::<String>::new());
    let collected = result.issues.0.lock().unwrap();
    assert_eq!(collected.total, 1);
    let issue = &collected.details.peek().unwrap();
    assert_eq!(issue.path, "");
    assert!(matches!(issue.phase, Phase::Walk));
    assert!(matches!(issue.category, Category::Name));
}

#[test]
fn each_scope_counts_all_errors_but_only_keeps_a_thousand() {
    let all = Issues::default();
    for _ in 0..2 {
        let part = Issues::default();
        for _ in 0..1_002 {
            part.record("/unsafe", Phase::Walk, ErrorKind::PermissionDenied.into());
        }
        all.extend(&part);
    }
    let collected = all.0.lock().unwrap();
    assert_eq!(collected.total, 2_004);
    assert_eq!(collected.details.len(), MAX_ISSUES);
    assert!(
        collected
            .details
            .iter()
            .all(|i| i.path.is_empty() && matches!(i.category, Category::Permission))
    );
}

#[tokio::test]
async fn vanished_files_have_the_phase_that_lost_them() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.flac");
    std::fs::write(&bad, b"wrong format").unwrap();
    let walk = walk::walk(dir.path());
    let issues = walk.issues;
    let items = walk
        .files
        .clone()
        .into_iter()
        .map(|file| plan::Item {
            id: None,
            file,
            fingerprint: None,
        })
        .collect();
    assert!(
        crate::scan::read::read_batch(dir.path(), items, issues.clone())
            .await
            .unwrap()
            .is_empty()
    );
    std::fs::remove_file(bad).unwrap();
    assert_eq!(
        plan::fingerprints(dir.path(), walk.files, issues.clone())
            .await
            .unwrap()
            .len(),
        0
    );
    let collected = issues.0.lock().unwrap();
    assert_eq!(collected.total, 2);
    assert!(collected.details.iter().any(|i| i.phase == Phase::Tags));
    assert!(
        collected
            .details
            .iter()
            .any(|i| i.phase == Phase::Fingerprint && i.category == Category::Read)
    );
}

#[tokio::test]
async fn snapshots_have_a_hard_limit_but_count_even_omitted_issues() {
    use crate::Scope;
    use melodico_core::library::health::unreadable::page;
    let (_dir, db) = melodico_core::db::testing::temp_db().await;
    let first = Issues::default();
    for _ in 0..1_002 {
        first.record("A", Phase::Walk, Category::Name);
    }
    first.save(&db, &Scope::Full, 1, &()).await.unwrap();
    let full = page(&db, &HealthQuery::default()).await.unwrap();
    assert_eq!((full.total, full.items.len()), (1000, 100));
    let latest = full.latest.unwrap();
    assert_eq!(latest.found, 1_002);
    assert!(latest.truncated);
    let next = Issues::default();
    next.record("B", Phase::Walk, Category::Unknown);
    next.save(&db, &Scope::partial(["B".to_owned()]), 2, &())
        .await
        .unwrap();
    let partial = page(&db, &HealthQuery::default()).await.unwrap();
    let latest = partial.latest.unwrap();
    assert_eq!(latest.found, 1);
    assert!(latest.truncated);
    assert_eq!(partial.total, 1000);
    Issues::default()
        .save(&db, &Scope::Full, 3, &())
        .await
        .unwrap();
    let final_page = page(&db, &HealthQuery::default()).await.unwrap();
    assert!(!final_page.latest.unwrap().truncated);
    assert_eq!(final_page.total, 0);
}

#[tokio::test]
async fn repeated_checks_preserve_rows_but_replaced_errors_are_detected() {
    use melodico_core::library::health::unreadable::page;
    let (_dir, db) = melodico_core::db::testing::temp_db().await;
    for scope in [Scope::Full, Scope::partial(["A".to_owned()])] {
        let save = |paths: [&str; 3], at| {
            let buffer = Issues::default();
            for path in paths {
                buffer.record(path, Phase::Tags, Category::Format);
            }
            buffer.save(&db, &scope, at, &())
        };
        save(["A/1", "A/2", "A/2"], 1).await.unwrap();
        save(["A/2", "A/2", "A/1"], 2).await.unwrap();
        let unchanged = page(&db, &HealthQuery::default()).await.unwrap();
        assert_eq!(unchanged.latest.unwrap().checked_at, 1);
        assert!(unchanged.items.iter().all(|i| i.observed_at == 1));
        save(["A/1", "A/1", "A/2"], 3).await.unwrap();
        let changed = page(&db, &HealthQuery::default()).await.unwrap();
        assert_eq!(changed.latest.unwrap().checked_at, 3);
        assert_eq!(
            changed
                .items
                .iter()
                .filter(|i| i.path.as_deref() == Some("A/1"))
                .count(),
            2
        );
    }
}

#[tokio::test]
async fn the_same_partial_result_at_capacity_keeps_the_truncation_notice() {
    use melodico_core::library::health::unreadable::page;
    let (_dir, db) = melodico_core::db::testing::temp_db().await;
    let full = Issues::default();
    for _ in 0..MAX_ISSUES {
        full.record("A", Phase::Walk, Category::Name);
    }
    full.save(&db, &Scope::Full, 1, &()).await.unwrap();
    let scope = Scope::partial(["B".to_owned()]);
    for at in [2, 3] {
        let partial = Issues::default();
        partial.record("B", Phase::Walk, Category::Read);
        partial.save(&db, &scope, at, &()).await.unwrap();
    }
    let report = page(&db, &HealthQuery::default()).await.unwrap();
    let latest = report.latest.unwrap();
    assert_eq!(latest.checked_at, 2);
    assert_eq!(latest.found, 1);
    assert!(latest.truncated);
}

#[tokio::test]
async fn reader_order_does_not_change_truncated_full_or_partial_reports() {
    use melodico_core::library::health::unreadable::page;
    let (_dir, db) = melodico_core::db::testing::temp_db().await;
    for (scope, start) in [(Scope::Full, 1), (Scope::partial(["B".to_owned()]), 3)] {
        for (at, paths) in [(start, ["B/2", "B/1"]), (start + 1, ["B/1", "B/2"])] {
            let buffer = Issues::default();
            if scope.is_full() {
                for _ in 1..MAX_ISSUES {
                    buffer.record("A", Phase::Walk, Category::Name);
                }
            }
            for path in paths {
                let part = Issues::default();
                part.record(path, Phase::Tags, Category::Format);
                buffer.extend(&part);
            }
            buffer.save(&db, &scope, at, &()).await.unwrap();
        }
        let report = page(&db, &HealthQuery::default()).await.unwrap();
        let latest = report.latest.unwrap();
        assert_eq!(report.total, 1000);
        assert!(latest.truncated);
        assert_eq!(latest.checked_at, start);
    }
}

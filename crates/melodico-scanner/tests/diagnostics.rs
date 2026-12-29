//! Music issues belong only to the last complete pass over each folder.
mod common;

use common::{Lib, tags};
use melodico_core::jobs::Progress;
use melodico_core::library::health::HealthQuery;
use melodico_core::library::health::unreadable::{IssueCategory, IssuePage, IssuePhase, page};
use melodico_scanner::progress::Observer;
use melodico_scanner::{ScanError, Scope, scan_with};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::sync::atomic::{AtomicBool, Ordering};

async fn issues(lib: &Lib) -> IssuePage {
    page(&lib.db, &HealthQuery::default()).await.unwrap()
}

#[tokio::test]
async fn broken_tags_and_links_are_distinct_and_a_partial_scan_keeps_the_other_folder() {
    let lib = Lib::new().await;
    lib.add("A/ok.flac", 440, 1, &tags("Song", "Artist", "Album"));
    fs::write(lib.path("A/broken.flac"), b"wrong format").unwrap();
    fs::create_dir(lib.path("AA")).unwrap();
    symlink("gone", lib.path("AA/bad.flac")).unwrap();
    let report = lib.scan().await;
    assert_eq!((report.added, report.failed), (1, 2));
    let full = issues(&lib).await;
    assert_eq!(full.total, 2);
    assert!(
        full.items
            .iter()
            .any(|i| matches!(i.phase, IssuePhase::Tags)
                && matches!(i.category, IssueCategory::Format)
                && i.path.as_deref() == Some("A/broken.flac"))
    );
    assert!(
        full.items
            .iter()
            .any(|i| matches!(i.phase, IssuePhase::Walk)
                && matches!(i.category, IssueCategory::Read))
    );
    fs::remove_file(lib.path("A/broken.flac")).unwrap();
    fs::remove_file(lib.path("AA/bad.flac")).unwrap();
    let partial = Scope::partial(["A".to_owned()]);
    let updated = scan_with(&lib.db, &lib.events, &lib.root, &partial, None, &())
        .await
        .unwrap();
    assert_eq!((updated.failed, updated.unchanged), (0, 1));
    let after = issues(&lib).await;
    assert_eq!(after.total, 1);
    assert_eq!(after.items[0].path.as_deref(), Some("AA/bad.flac"));
    let scope = after.latest.unwrap();
    assert_eq!((scope.folder_count, scope.found), (1, 0));
    assert_eq!(scope.folders.unwrap(), ["A"]);
    assert_eq!(lib.scan().await.failed, 0);
    assert_eq!(issues(&lib).await.total, 0);
}

#[derive(Default)]
struct StopAfterReport(AtomicBool);
impl Observer for StopAfterReport {
    fn report(&self, _: Progress) {
        self.0.store(true, Ordering::Relaxed);
    }
    fn cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[tokio::test]
async fn cancellation_or_refusal_keeps_the_previous_successful_report() {
    let lib = Lib::new().await;
    lib.add("A/ok.flac", 440, 1, &tags("Song", "Artist", "Album"));
    fs::write(lib.path("A/broken.flac"), b"invalid").unwrap();
    assert_eq!(lib.scan().await.failed, 1);
    fs::remove_file(lib.path("A/broken.flac")).unwrap();
    let result = scan_with(
        &lib.db,
        &lib.events,
        &lib.root,
        &Scope::Full,
        None,
        &StopAfterReport::default(),
    )
    .await;
    assert!(matches!(result, Err(ScanError::Cancelled)));
    assert_eq!(issues(&lib).await.total, 1);
    fs::remove_dir_all(&lib.root).unwrap();
    assert!(matches!(lib.try_scan().await, Err(ScanError::Refused(_))));
    assert_eq!(issues(&lib).await.total, 1);
}

#[tokio::test]
async fn a_denied_folder_protects_the_track_and_a_changed_file_reports_permissions() {
    let lib = Lib::new().await;
    let tags = tags("Song", "Artist", "Album");
    lib.add("A/ok.flac", 440, 1, &tags);
    lib.add("B/new.flac", 444, 1, &tags);
    assert_eq!(lib.scan().await.added, 2);
    let folder = lib.path("A");
    let file = lib.path("B/new.flac");
    lib.retag("B/new.flac", &tags);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let privileged = fs::read_dir(&folder).is_ok();
    let result = lib.try_scan().await;
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    if privileged {
        return;
    }
    let report = result.unwrap();
    assert_eq!((report.failed, report.missing), (2, 0));
    let page = issues(&lib).await;
    assert_eq!(page.total, 2);
    assert!(
        page.items
            .iter()
            .all(|i| matches!(i.category, IssueCategory::Permission))
    );
    assert_eq!(lib.scan().await.failed, 0);
    assert_eq!(issues(&lib).await.total, 0);
}

#[tokio::test]
async fn a_hidden_path_still_belongs_to_its_folder_on_linux() {
    let lib = Lib::new().await;
    lib.add("A:/ok.flac", 440, 1, &tags("Song", "Artist", "Album"));
    fs::write(lib.path("A:/bad.flac"), b"broken").unwrap();
    lib.scan().await;
    let scope = Scope::partial(["A:".to_owned()]);
    for expected in [1, 1, 0] {
        if expected == 0 {
            fs::remove_file(lib.path("A:/bad.flac")).unwrap();
        }
        scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
            .await
            .unwrap();
        let report = issues(&lib).await;
        assert_eq!(report.total, expected);
        assert!(report.items.iter().all(|issue| issue.path.is_none()));
    }
}

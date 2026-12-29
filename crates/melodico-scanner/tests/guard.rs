//! Protection from an unmounted music folder: the scan stops, touches nothing and tells
//! the admins; a removal the admin confirms goes through.

mod common;

use common::{Lib, tags};
use melodico_core::events::Audience;
use melodico_core::library::health::HealthQuery;
use melodico_scanner::guard::{CONFIRM_REMOVAL, Reason, Refusal};
use melodico_scanner::{ScanError, Scope, scan_with};

const MISSING: &str = "SELECT COUNT(*) FROM tracks WHERE missing_since IS NOT NULL";

async fn library() -> Lib {
    let lib = Lib::new().await;
    for n in 0..4 {
        lib.add(
            &format!("A/0{n}.flac"),
            300 + 10 * n,
            1,
            &tags(&format!("T{n}"), "X", "A"),
        );
    }
    lib.scan().await;
    lib
}

/// Scans, expects the refusal `reason` and the event for the admins, and checks nothing changed.
async fn refused(lib: &Lib, reason: Reason, missing: usize) {
    let mut events = lib.events.subscribe();
    let Err(ScanError::Refused(refusal)) = lib.try_scan().await else {
        panic!("the scan went on");
    };
    let expected = Refusal {
        reason,
        missing,
        known: 4,
    };
    assert_eq!(refusal, expected);
    let event = events.try_recv().unwrap();
    assert_eq!(
        (event.name, event.audience),
        ("library.unmounted", Audience::Admins)
    );
    assert_eq!(*event.data, *serde_json::to_string(&expected).unwrap());
    assert_eq!(lib.count(MISSING).await, 0);
    let page = melodico_core::library::health::missing(&lib.db, &HealthQuery::default())
        .await
        .unwrap();
    assert_eq!(page.total, 0);
    assert_eq!(lib.count("SELECT COUNT(*) FROM tracks").await, 4);
}

#[tokio::test]
async fn an_unmounted_folder_stops_the_scan() {
    let lib = library().await;
    let away = tempfile::tempdir().unwrap();
    std::fs::rename(&lib.root, away.path().join("music")).unwrap();
    refused(&lib, Reason::Missing, 0).await;
    // An empty mount point.
    std::fs::create_dir(&lib.root).unwrap();
    refused(&lib, Reason::Empty, 4).await;
    // Mounted again: nothing was lost.
    std::fs::remove_dir(&lib.root).unwrap();
    std::fs::rename(away.path().join("music"), &lib.root).unwrap();
    assert_eq!(lib.scan().await.unchanged, 4);
}

#[tokio::test]
async fn only_a_scan_of_the_whole_folder_tells_that_it_is_mounted() {
    let lib = library().await;
    let mut events = lib.events.subscribe();
    // The watcher scans the top folder: a full scan too.
    for (folder, told) in [("", true), ("A", false)] {
        let scope = Scope::partial([folder.to_owned()]);
        scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
            .await
            .unwrap();
        let event = events.try_recv().ok().map(|e| (e.name, e.audience));
        assert_eq!(event, told.then_some(("library.mounted", Audience::Admins)));
    }
}

#[tokio::test]
async fn more_than_a_quarter_missing_stops_the_scan_until_an_admin_confirms() {
    let lib = library().await;
    std::fs::remove_file(lib.path("A/00.flac")).unwrap();
    std::fs::remove_file(lib.path("A/01.flac")).unwrap();
    refused(&lib, Reason::TooManyMissing, 2).await;
    refused(&lib, Reason::TooManyMissing, 2).await;

    melodico_scanner::confirm_removal(&lib.db).await.unwrap();
    let report = lib.scan().await;
    assert_eq!((report.unchanged, report.missing), (2, 2));
    assert_eq!(lib.count(MISSING).await, 2);
    // The confirmation counts once.
    let left: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
        .bind(CONFIRM_REMOVAL)
        .fetch_optional(lib.db.read())
        .await
        .unwrap();
    assert_eq!(left, None);
}

#[tokio::test]
async fn a_confirmed_empty_folder_marks_every_track_missing() {
    let lib = library().await;
    std::fs::remove_dir_all(lib.path("A")).unwrap();
    melodico_scanner::confirm_removal(&lib.db).await.unwrap();
    assert_eq!(lib.scan().await.missing, 4);
    assert_eq!(lib.count(MISSING).await, 4);
}

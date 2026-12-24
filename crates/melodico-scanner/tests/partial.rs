//! Identity and the global removal guard when only some folders are walked.

mod common;

use common::{Lib, tags};
use melodico_scanner::guard::{Reason, Refusal};
use melodico_scanner::{Report, ScanError, Scope, scan_with};

async fn library() -> Lib {
    let lib = Lib::new().await;
    for (folder, tone) in [("A", 300), ("AB", 350), ("C", 400), ("D", 450)] {
        lib.add(
            &format!("{folder}/1.flac"),
            tone,
            1,
            &tags("One", "X", folder),
        );
    }
    lib.scan().await;
    lib
}

async fn partial(lib: &Lib, folders: &[&str]) -> Result<Report, ScanError> {
    let scope = Scope::partial(folders.iter().map(|name| (*name).to_owned()));
    scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &()).await
}

#[tokio::test]
async fn a_missing_file_can_return_at_its_path_or_in_another_scope() {
    let lib = library().await;
    let id = lib.id("A/1.flac").await;
    lib.rename("A/1.flac", "B/1.flac");
    // Exactly one quarter is allowed. Only A was walked.
    let first = partial(&lib, &["A"]).await.unwrap();
    assert_eq!((first.missing, first.unchanged), (1, 0));
    lib.rename("B/1.flac", "A/1.flac");
    let back = partial(&lib, &["A"]).await.unwrap();
    assert_eq!((back.changed, back.moved), (1, 0));
    assert_eq!(lib.id("A/1.flac").await, id);

    lib.rename("A/1.flac", "B/1.flac");
    assert_eq!(partial(&lib, &["A"]).await.unwrap().missing, 1);
    let moved = partial(&lib, &["B"]).await.unwrap();
    assert_eq!((moved.moved, moved.added), (1, 0));
    assert_eq!(lib.id("B/1.flac").await, id);
    lib.rename("B/1.flac", "C/2.flac");
    let moved = partial(&lib, &["B", "C"]).await.unwrap();
    assert_eq!((moved.moved, moved.missing, moved.unchanged), (1, 0, 1));
    assert_eq!(lib.id("C/2.flac").await, id);
}

#[tokio::test]
async fn the_guard_counts_only_present_tracks_and_refuses_an_unreadable_root() {
    let lib = library().await;
    std::fs::remove_file(lib.path("A/1.flac")).unwrap();
    assert_eq!(partial(&lib, &["A"]).await.unwrap().missing, 1);
    std::fs::remove_file(lib.path("AB/1.flac")).unwrap();
    // One of the three still present, above a quarter.
    assert!(matches!(
        partial(&lib, &["AB"]).await,
        Err(ScanError::Refused(Refusal {
            reason: Reason::TooManyMissing,
            missing: 1,
            known: 3
        }))
    ));
    std::fs::rename(&lib.root, lib.root.with_file_name("away")).unwrap();
    assert!(matches!(
        partial(&lib, &["C"]).await,
        Err(ScanError::Refused(Refusal {
            reason: Reason::Missing,
            missing: 0,
            known: 3
        }))
    ));
    assert_eq!(
        lib.count("SELECT count(*) FROM tracks WHERE missing_since IS NULL")
            .await,
        3
    );
}

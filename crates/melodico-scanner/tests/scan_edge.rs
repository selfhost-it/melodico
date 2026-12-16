//! A scan of the whole `edge` library: the files that cannot be read are counted and
//! the scan goes on; a second scan reads nothing again.

mod common;

use std::fs::{self, File, Permissions};
use std::os::unix::fs::PermissionsExt;

use common::{Lib, tags};
use melodico_scanner::Report;

#[tokio::test]
async fn the_edge_library_scans_and_two_broken_files_do_not_stop_it() {
    let lib = Lib::new().await;
    synthlib::edge::build(&lib.root).unwrap();
    let found = melodico_scanner::walk::walk(&lib.root).files.len();

    let first = lib.scan().await;
    assert_eq!(
        first,
        Report {
            added: found - 2,
            failed: 2,
            ..Report::default()
        }
    );
    let tracks = i64::try_from(found - 2).unwrap();
    assert_eq!(lib.count("SELECT COUNT(*) FROM tracks").await, tracks);
    // "Ogni formato" and "Giallo"; "Rosso" has embedded pictures too, but its cover.jpg wins.
    let covers = "SELECT COUNT(*) FROM albums WHERE cover_source = 'embedded'";
    assert_eq!(lib.count(covers).await, 2);
    // The scan no longer looks for pictures while it reads the tags.
    let marked = "SELECT COUNT(*) FROM tracks WHERE has_embedded_cover";
    assert_eq!(lib.count(marked).await, 0);
    let title: String =
        sqlx::query_scalar("SELECT title FROM tracks WHERE path = 'Senza tag/02. Vento.mp3'")
            .fetch_one(lib.db.read())
            .await
            .unwrap();
    assert_eq!(title, "Vento");

    // The broken files are new at every scan: they are read again, and fail again.
    let second = lib.scan().await;
    assert_eq!(
        (second.unchanged, second.added, second.failed),
        (found - 2, 0, 2)
    );
}

#[tokio::test]
async fn a_new_file_that_cannot_be_opened_is_failed_while_a_track_is_missing() {
    let lib = Lib::new().await;
    for n in 0..4 {
        let path = format!("A/0{n}.flac");
        lib.add(&path, 300 + 10 * n, 1, &tags(&format!("T{n}"), "X", "A"));
    }
    lib.scan().await;
    fs::remove_file(lib.path("A/00.flac")).unwrap();
    // A track is missing, so the new file is fingerprinted before its tags are read.
    lib.add("Z/x.flac", 500, 1, &tags("Nuovo", "Y", "Z"));
    fs::set_permissions(lib.path("Z/x.flac"), Permissions::from_mode(0o000)).unwrap();
    if File::open(lib.path("Z/x.flac")).is_ok() {
        // Root opens any file: nothing to test.
        return;
    }
    let report = lib.scan().await;
    assert_eq!(
        report,
        Report {
            unchanged: 3,
            missing: 1,
            failed: 1,
            ..Report::default()
        }
    );
}

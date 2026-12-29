//! The identity rules of the tracks (docs/scan.md), scan after scan: a track keeps its id, and with it ratings and
//! plays, when its file changes, moves, or moves and changes.

mod common;

use common::{Lib, tags};
use melodico_core::library::health::HealthQuery;
use melodico_core::library::health::missing as missing_tracks;
use melodico_scanner::Report;
use synthlib::catalog::Tags;

const RATE_AND_PLAY: &str = "
    INSERT INTO users (id, username, display_name) VALUES (1, 'ada', 'Ada');
    INSERT INTO ratings (user_id, kind, ref_id, rating) SELECT 1, 'track', id, 5 FROM tracks;
    INSERT INTO ratings (user_id, kind, ref_id, rating) SELECT 1, 'album', id, 4 FROM albums;
    INSERT INTO plays (user_id, track_id, played_at, source) SELECT 1, id, 100, 'web' FROM tracks;";

const RATED_TRACKS: &str = "SELECT COUNT(*) FROM ratings JOIN tracks ON tracks.id = ref_id
                            WHERE kind = 'track'";
const RATED_ALBUMS: &str = "SELECT COUNT(*) FROM ratings JOIN albums ON albums.id = ref_id
                            WHERE kind = 'album'";
const PLAYS: &str = "SELECT COUNT(*) FROM plays";

async fn album_of(lib: &Lib, path: &str) -> (i64, String) {
    sqlx::query_as(
        "SELECT a.id, f.path FROM tracks t JOIN albums a ON a.id = t.album_id
         JOIN folders f ON f.id = a.folder_id WHERE t.path = ?",
    )
    .bind(path)
    .fetch_one(lib.db.read())
    .await
    .unwrap()
}

#[tokio::test]
async fn a_second_scan_without_changes_reads_nothing() {
    let lib = Lib::new().await;
    for (n, title) in ["Uno", "Due", "Tre"].into_iter().enumerate() {
        let freq = 300 + 10 * u32::try_from(n).unwrap();
        lib.add(
            &format!("A/0{n} - {title}.flac"),
            freq,
            1,
            &tags(title, "Lena Varo", "A"),
        );
    }
    let first = lib.scan().await;
    assert_eq!(
        first,
        Report {
            added: 3,
            ..Report::default()
        }
    );
    let second = lib.scan().await;
    assert_eq!(
        second,
        Report {
            unchanged: 3,
            ..Report::default()
        }
    );
    assert_eq!(lib.count("SELECT COUNT(*) FROM albums").await, 1);
    assert_eq!(lib.count("SELECT COUNT(*) FROM folders").await, 1);
}

#[tokio::test]
async fn a_changed_file_keeps_its_id() {
    let lib = Lib::new().await;
    lib.add("A/01.flac", 300, 1, &tags("Uno", "Lena Varo", "A"));
    lib.scan().await;
    let id = lib.id("A/01.flac").await;
    lib.retag("A/01.flac", &tags("Uno (live)", "Lena Varo", "A"));
    let report = lib.scan().await;
    assert_eq!(
        report,
        Report {
            changed: 1,
            ..Report::default()
        }
    );
    assert_eq!(lib.id("A/01.flac").await, id);
    let title: String = sqlx::query_scalar("SELECT title FROM tracks WHERE id = ?")
        .bind(id)
        .fetch_one(lib.db.read())
        .await
        .unwrap();
    assert_eq!(title, "Uno (live)");
}

#[tokio::test]
async fn a_moved_file_keeps_its_id_ratings_and_plays() {
    let lib = Lib::new().await;
    lib.add("A/01.flac", 300, 1, &tags("Uno", "Lena Varo", "A"));
    lib.add("A/02.flac", 310, 1, &tags("Due", "Lena Varo", "A"));
    lib.scan().await;
    lib.exec(RATE_AND_PLAY).await;
    let id = lib.id("A/01.flac").await;
    lib.rename("A/01.flac", "B/uno.flac");
    let report = lib.scan().await;
    assert_eq!(
        report,
        Report {
            unchanged: 1,
            moved: 1,
            ..Report::default()
        }
    );
    assert_eq!(lib.id("B/uno.flac").await, id);
    assert_eq!(lib.count(RATED_TRACKS).await, 2);
    assert_eq!(lib.count(PLAYS).await, 2);
    // One track of two is no majority: the album stays in A, and B has an album of its own.
    assert_eq!(album_of(&lib, "B/uno.flac").await.1, "B");
    assert_eq!(album_of(&lib, "A/02.flac").await.1, "A");
}

#[tokio::test]
async fn moving_a_whole_folder_keeps_ids_album_ratings_and_plays() {
    let lib = Lib::new().await;
    let titles = ["Uno", "Due", "Tre"];
    for (n, title) in titles.into_iter().enumerate() {
        let freq = 400 + 10 * u32::try_from(n).unwrap();
        let path = format!("Lena Varo/2020 – Neve/0{n} - {title}.flac");
        lib.add(&path, freq, 1, &tags(title, "Lena Varo", "Neve"));
    }
    lib.scan().await;
    lib.exec(RATE_AND_PLAY).await;
    let before = lib.id("Lena Varo/2020 – Neve/00 - Uno.flac").await;
    let (album, _) = album_of(&lib, "Lena Varo/2020 – Neve/00 - Uno.flac").await;
    std::fs::create_dir_all(lib.path("Archivio")).unwrap();
    lib.rename("Lena Varo/2020 – Neve", "Archivio/Neve (2020)");

    let report = lib.scan().await;
    assert_eq!(
        report,
        Report {
            moved: 3,
            ..Report::default()
        }
    );
    let uno = "Archivio/Neve (2020)/00 - Uno.flac";
    assert_eq!(lib.id(uno).await, before);
    assert_eq!(
        album_of(&lib, uno).await,
        (album, "Archivio/Neve (2020)".to_owned())
    );
    assert_eq!(lib.count(RATED_TRACKS).await, 3);
    assert_eq!(lib.count(RATED_ALBUMS).await, 1);
    assert_eq!(lib.count(PLAYS).await, 3);
    assert_eq!(lib.count("SELECT COUNT(*) FROM albums").await, 1);
    // The old folders are gone; "Lena Varo" had nothing else.
    let folders: Vec<String> = sqlx::query_scalar("SELECT path FROM folders ORDER BY path")
        .fetch_all(lib.db.read())
        .await
        .unwrap();
    assert_eq!(folders, ["Archivio", "Archivio/Neve (2020)"]);
}

#[tokio::test]
async fn a_moved_and_changed_file_is_found_by_its_tags() {
    let lib = Lib::new().await;
    lib.add("A/01.flac", 300, 2, &tags("Neve", "Lena Varo", "A"));
    lib.add("A/02.flac", 310, 1, &tags("Due", "Lena Varo", "A"));
    lib.scan().await;
    let id = lib.id("A/01.flac").await;
    let print = |lib: &Lib| {
        let db = lib.db.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT fingerprint FROM tracks WHERE id = ?")
                .bind(id)
                .fetch_one(db.read())
                .await
                .unwrap()
        }
    };
    let before = print(&lib).await;
    // An imported title: rule 4 compares the title of the file.
    lib.exec(
        r#"UPDATE tracks SET title = 'Neve (Remastered)',
                             override_values = '{"title":"Neve (Remastered)"}'
            WHERE path = 'A/01.flac'"#,
    )
    .await;
    lib.rename("A/01.flac", "B/neve.flac");
    // A tag longer than the padding: the size, and so the fingerprint, change.
    lib.retag(
        "B/neve.flac",
        &tags("  NEVE", "Lena Varo", &"x".repeat(9000)),
    );

    let report = lib.scan().await;
    assert_eq!(
        report,
        Report {
            unchanged: 1,
            moved: 1,
            ..Report::default()
        }
    );
    assert_eq!(lib.id("B/neve.flac").await, id);
    assert_ne!(print(&lib).await, before);
    let title: String = sqlx::query_scalar("SELECT title FROM tracks WHERE id = ?")
        .bind(id)
        .fetch_one(lib.db.read())
        .await
        .unwrap();
    assert_eq!(title, "Neve (Remastered)");
}

#[tokio::test]
async fn a_moved_and_changed_file_without_a_title_tag_is_found_by_its_name() {
    let lib = Lib::new().await;
    let untitled = |album: &str| Tags {
        title: None,
        ..tags("", "Lena Varo", album)
    };
    lib.add("A/01 - Neve.flac", 300, 2, &untitled("A"));
    lib.scan().await;
    let id = lib.id("A/01 - Neve.flac").await;
    // An imported title: rule 4 compares the title the name gives.
    lib.exec(
        r#"UPDATE tracks SET title = 'Neve (Remastered)',
                             override_values = '{"title":"Neve (Remastered)"}'
            WHERE path = 'A/01 - Neve.flac'"#,
    )
    .await;
    lib.rename("A/01 - Neve.flac", "B/01 - Neve.flac");
    // A tag longer than the padding: the size, and so the fingerprint, change.
    lib.retag("B/01 - Neve.flac", &untitled(&"x".repeat(9000)));

    let report = lib.scan().await;
    assert_eq!(
        report,
        Report {
            moved: 1,
            ..Report::default()
        }
    );
    assert_eq!(lib.id("B/01 - Neve.flac").await, id);
}

#[tokio::test]
async fn a_missing_track_is_kept_and_found_again_with_its_data() {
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
    lib.exec(RATE_AND_PLAY).await;
    let id = lib.id("A/00.flac").await;
    let away = tempfile::tempdir().unwrap();
    std::fs::rename(lib.path("A/00.flac"), away.path().join("00.flac")).unwrap();

    let report = lib.scan().await;
    assert_eq!(
        report,
        Report {
            unchanged: 3,
            missing: 1,
            ..Report::default()
        }
    );
    let missing = "SELECT COUNT(*) FROM tracks WHERE missing_since IS NOT NULL";
    assert_eq!(lib.count(missing).await, 1);
    // Exactly one quarter missing passes the guard.
    let page = missing_tracks(&lib.db, &HealthQuery::default())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id, id);
    assert_eq!(page.items[0].path.as_deref(), Some("A/00.flac"));
    assert_eq!(lib.count(PLAYS).await, 4);

    std::fs::create_dir_all(lib.path("B")).unwrap();
    std::fs::rename(away.path().join("00.flac"), lib.path("B/00.flac")).unwrap();
    let report = lib.scan().await;
    assert_eq!(
        report,
        Report {
            unchanged: 3,
            moved: 1,
            ..Report::default()
        }
    );
    assert_eq!(lib.id("B/00.flac").await, id);
    assert_eq!(lib.count(missing).await, 0);
    assert_eq!(
        missing_tracks(&lib.db, &HealthQuery::default())
            .await
            .unwrap()
            .total,
        0
    );
    assert_eq!(lib.count(PLAYS).await, 4);
    assert_eq!(lib.count(RATED_TRACKS).await, 4);
}

#[tokio::test]
async fn missing_tracks_go_after_the_days_of_the_setting() {
    let lib = Lib::new().await;
    // 2 tracks of 9 go missing: under the 25% that stops a scan.
    for n in 0..8 {
        lib.add(
            &format!("A/0{n}.flac"),
            300 + 10 * n,
            1,
            &tags(&format!("T{n}"), "X", "A"),
        );
    }
    lib.add("B/01.flac", 500, 1, &tags("Solo", "Y", "B"));
    lib.scan().await;
    std::fs::remove_file(lib.path("A/00.flac")).unwrap();
    std::fs::remove_dir_all(lib.path("B")).unwrap();
    let report = lib.scan().await;
    assert_eq!((report.missing, report.removed), (2, 0));

    // 364 days later nothing goes; after 366 both do, with album and folder B.
    lib.exec(
        "UPDATE tracks SET missing_since = unixepoch() - 364 * 86400
              WHERE missing_since IS NOT NULL",
    )
    .await;
    assert_eq!(lib.scan().await.removed, 0);
    lib.exec(
        "UPDATE tracks SET missing_since = unixepoch() - 366 * 86400
              WHERE missing_since IS NOT NULL",
    )
    .await;
    assert_eq!(lib.scan().await.removed, 2);
    assert_eq!(lib.count("SELECT COUNT(*) FROM tracks").await, 7);
    assert_eq!(lib.count("SELECT COUNT(*) FROM albums").await, 1);
    assert_eq!(lib.count("SELECT COUNT(*) FROM folders").await, 1);
}

#[tokio::test]
async fn the_setting_changes_the_days() {
    let lib = Lib::new().await;
    for n in 0..8 {
        lib.add(
            &format!("A/0{n}.flac"),
            300 + 10 * n,
            1,
            &tags(&format!("T{n}"), "X", "A"),
        );
    }
    lib.scan().await;
    lib.exec("INSERT INTO settings (key, value) VALUES ('scan.missing_days', '30')")
        .await;
    std::fs::remove_file(lib.path("A/00.flac")).unwrap();
    let report = lib.scan().await;
    assert_eq!((report.missing, report.removed), (1, 0));
    let page = missing_tracks(&lib.db, &HealthQuery::default())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(
        page.items[0].eligible_at - page.items[0].missing_since,
        30 * 86_400
    );
    lib.exec(
        "UPDATE tracks SET missing_since = unixepoch() - 31 * 86400
              WHERE missing_since IS NOT NULL",
    )
    .await;
    assert_eq!(lib.scan().await.removed, 1);
    assert_eq!(
        missing_tracks(&lib.db, &HealthQuery::default())
            .await
            .unwrap()
            .total,
        0
    );

    lib.exec("UPDATE settings SET value = '0' WHERE key = 'scan.missing_days'")
        .await;
    std::fs::remove_file(lib.path("A/01.flac")).unwrap();
    let report = lib.scan().await;
    assert_eq!((report.missing, report.removed), (1, 1));
    assert_eq!(
        missing_tracks(&lib.db, &HealthQuery::default())
            .await
            .unwrap()
            .total,
        0
    );
}

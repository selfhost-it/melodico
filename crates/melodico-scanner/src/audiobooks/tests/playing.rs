//! A page that plays a book keeps the files and times it had at the start, while scans change them.
use std::{fs, process::Command};

use melodico_core::audiobooks;
use melodico_core::db::testing::temp_db;
use serde_json::json;

use super::{finished, positions::scan};

const HOUR: i64 = 3_600_000;
const MINUTE: i64 = 60_000;

#[tokio::test]
async fn the_place_of_a_book_that_plays_follows_its_file_through_the_scans() {
    let root = tempfile::tempdir().unwrap();
    let away = tempfile::tempdir().unwrap();
    // Four files of an hour, and the first one is missing.
    let first = away.path().join("a.flac");
    let silence = "anullsrc=r=8000:cl=mono:d=3600";
    let encoded = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", silence])
        .arg(&first)
        .status();
    assert!(encoded.unwrap().success());
    for name in ["b.flac", "c.flac", "d.flac"] {
        fs::copy(&first, root.path().join(name)).unwrap();
    }
    let (_data, db) = temp_db().await;
    let jobs = scan(&db, root.path()).await;
    let files = audiobooks::detail(&db, 1, 1).await.unwrap().files;
    let [c, d] = [files[1].id, files[2].id];
    // Where the server puts a save: the position the page counts, and the point in its file.
    let save = async |position: i64, file: Option<(i64, i64)>| {
        let file = file.map(|(id, at)| json!({ "id": id, "position_ms": at }));
        let at = serde_json::from_value(json!({ "position_ms": position, "file": file })).unwrap();
        let saved = audiobooks::save(&db, 1, 1, &at, true).await.unwrap();
        let saved = saved.unwrap();
        (saved.position_ms, saved.chapter_idx)
    };
    let quarter = 15 * MINUTE;
    assert_eq!(
        save(HOUR + quarter, Some((c, quarter))).await,
        (HOUR + quarter, 1)
    );

    // The first file is back. Fifteen seconds later the page still counts without it: 1:15:15.
    let back = root.path().join("a.flac");
    fs::rename(&first, &back).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let later = quarter + 15_000;
    assert_eq!(
        save(HOUR + later, Some((c, later))).await,
        (2 * HOUR + later, 2)
    );
    // From a client that sends only the position, that is a place in the second file.
    assert_eq!(save(HOUR + later, None).await, (HOUR + later, 1));

    // It goes again, for a page that opened the four files.
    fs::rename(&back, &first).unwrap();
    crate::confirm_audiobook_removal(&db).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(
        save(2 * HOUR + later, Some((c, later))).await,
        (HOUR + later, 1)
    );
    // The end the page knows is past the end the book has now.
    assert_eq!(save(4 * HOUR, Some((d, HOUR))).await, (3 * HOUR, 2));
}

use std::collections::HashMap;

use melodico_core::db::testing::temp_db;

use super::{Changes, Known, classify, known};
use crate::walk::Found;

fn found(path: &str, size: u64, mtime: i64) -> Found {
    Found {
        path: path.to_owned(),
        size,
        mtime,
    }
}

fn track(id: i64, size: i64, mtime: i64, missing: bool) -> Known {
    Known {
        id,
        size,
        mtime,
        missing,
    }
}

#[test]
fn files_and_tracks_fall_into_four_sets() {
    let known = HashMap::from([
        ("same.flac".to_owned(), track(1, 10, 100, false)),
        ("bigger.flac".to_owned(), track(2, 10, 100, false)),
        ("touched.flac".to_owned(), track(3, 10, 100, false)),
        ("back.flac".to_owned(), track(4, 10, 100, true)),
        ("gone.flac".to_owned(), track(5, 10, 100, false)),
        ("still gone.flac".to_owned(), track(6, 10, 100, true)),
    ]);
    let files = vec![
        found("same.flac", 10, 100),
        found("bigger.flac", 11, 100),
        found("touched.flac", 10, 101),
        found("back.flac", 10, 100),
        found("new.flac", 10, 100),
    ];
    let changes = classify(files, known, &[]);
    assert_eq!(
        changes,
        Changes {
            unchanged: 1,
            changed: vec![
                (2, found("bigger.flac", 11, 100)),
                (3, found("touched.flac", 10, 101)),
                (4, found("back.flac", 10, 100)),
            ],
            new: vec![found("new.flac", 10, 100)],
            missing: vec![5],
        }
    );
}

#[test]
fn tracks_under_an_unreadable_path_are_not_missing() {
    let known = HashMap::from([
        ("A/1.flac".to_owned(), track(1, 1, 1, false)),
        ("AB/1.flac".to_owned(), track(2, 1, 1, false)),
        ("B.flac".to_owned(), track(3, 1, 1, false)),
    ]);
    let changes = classify(
        Vec::new(),
        known.clone(),
        &["A".to_owned(), "B.flac".to_owned()],
    );
    assert_eq!(changes.missing, [2]);
    let changes = classify(Vec::new(), known, &[String::new()]);
    assert_eq!(changes.missing, [0i64; 0]);
}

#[tokio::test]
async fn known_reads_every_track_by_path() {
    let (_dir, db) = temp_db().await;
    sqlx::query(
        "INSERT INTO folders (id, path, name, mtime) VALUES (1, 'A', 'A', 0);
         INSERT INTO albums (id, folder_id, title, sort_title) VALUES (1, 1, 'A', 'a');
         INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                             title, sort_title, codec, container, is_lossless, is_hires, missing_since)
         VALUES (7, 1, 1, 'A/1.flac', 10, 100, 'f', 't', 't', 'flac', 'flac', 1, 0, NULL),
                (8, 1, 1, 'A/2.flac', 20, 200, 'g', 't', 't', 'flac', 'flac', 1, 0, 5);",
    )
    .execute(db.write())
    .await
    .unwrap();
    let known = known(&db).await.unwrap();
    assert_eq!(known.len(), 2);
    assert_eq!(known["A/1.flac"], track(7, 10, 100, false));
    assert_eq!(known["A/2.flac"], track(8, 20, 200, true));
}

use std::collections::HashMap;

use melodico_core::db::Db;
use melodico_core::db::testing::temp_db;

use super::{Changes, Known, classify, known};
use crate::Scope;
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

/// Compare with loading every path and filtering it in Rust, including the whole-library data.
async fn check_scope(db: &Db, scope: &Scope, files: &[Found]) {
    let mut all = known(db).await.unwrap();
    let mut missing: Vec<_> = all.values().filter(|k| k.missing).map(|k| k.id).collect();
    missing.sort_unstable();
    let present = all.len() - missing.len();
    all.retain(|path, _| scope.contains(path));
    let outside = present - all.values().filter(|k| !k.missing).count();
    let mut got = super::snapshot(db, scope).await.unwrap();
    got.was_missing.sort_unstable();
    assert_eq!(got.was_missing, missing);
    assert_eq!((got.present, got.outside), (present, outside));
    assert_eq!(got.paths, all, "{scope:?}");
    let files: Vec<_> = files
        .iter()
        .filter(|f| scope.contains(&f.path))
        .cloned()
        .collect();
    assert_eq!(
        classify(files.clone(), got.paths, &[]),
        classify(files, all, &[])
    );
}

#[tokio::test]
async fn scoped_paths_match_filtering_the_entire_library() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(
        "INSERT INTO folders (id, path, name, mtime) VALUES (1, 'A', 'A', 0);
         INSERT INTO albums (id, folder_id, title, sort_title) VALUES (1, 1, 'A', 'a');",
    )
    .execute(db.write())
    .await
    .unwrap();
    let paths = [
        "A",
        "A/1",
        "A/CD1/2",
        "A0",
        "a/2",
        "AB/3",
        "A./4",
        "A /5",
        "È/東京/♥",
        "È/東京",
        "È/東京2/1",
        "x%_[?]*'/1",
        "xy/2",
    ];
    let mut files = vec![found("A/new", 1, 1)];
    for (i, path) in paths.into_iter().enumerate() {
        sqlx::query(
            "INSERT INTO tracks (album_id, folder_id, path, file_size, file_mtime, fingerprint,
                                 title, sort_title, codec, container, is_lossless, is_hires, missing_since)
             VALUES (1, 1, ?, 1, 1, 'f', 't', 't', 'flac', 'flac', 1, 0, ?)",
        )
        .bind(path)
        .bind((i % 3 == 0).then_some(1))
        .execute(db.write())
        .await
        .unwrap();
        if i % 4 != 2 {
            files.push(found(path, 1, 1));
        }
    }
    for dirs in [
        &["A"][..],
        &["AB"],
        &["È/東京"],
        &["x%_[?]*'"],
        &["A", "AB", "È/東京"],
        &["A/CD1", "A", "A"],
        &[""],
        &["/"],
        &[],
    ] {
        check_scope(
            &db,
            &Scope::partial(dirs.iter().map(|s| (*s).into())),
            &files,
        )
        .await;
    }
}

#[tokio::test]
#[ignore = "release measurement of path selection with 100,000 synthetic rows"]
async fn time_path_selection() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(
        "INSERT INTO folders (id, path, name, mtime) VALUES (1, 'x', 'x', 1);
         INSERT INTO albums (id, folder_id, title, sort_title) VALUES (1, 1, 'X', 'x');
         WITH RECURSIVE seq(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM seq WHERE i<99999)
         INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                             title, sort_title, duration_ms, codec, container, is_lossless, is_hires,
                             missing_since)
         SELECT i, 1, 1, printf('Artist%04d/Album%05d/%06d.mp3', i/100, i/10, i), 10, 1, i,
                'track', 'track', 5000, 'mp3', 'mp3', 0, 0, CASE WHEN i%100=0 THEN 1 END
         FROM seq;",
    )
    .execute(db.write())
    .await
    .unwrap();
    let scope = Scope::partial(["Artist0123/Album01234".to_owned()]);
    check_scope(&db, &scope, &[]).await;
    for _ in 0..5 {
        for kind in [&Scope::Full, &scope] {
            let start = std::time::Instant::now();
            let mut rows = super::snapshot(&db, kind).await.unwrap();
            let fetched = rows.paths.len();
            if kind.is_full() {
                rows.paths.retain(|path, _| scope.contains(path));
                rows.outside = rows.present - rows.paths.values().filter(|k| !k.missing).count();
            }
            println!(
                "{fetched} paths in {:?}, {} missing ids, {} outside",
                start.elapsed(),
                rows.was_missing.len(),
                rows.outside
            );
            assert_eq!(rows.paths.len(), 10);
            assert_eq!((rows.present, rows.outside), (99_000, 98_990));
            assert_eq!(rows.was_missing.len(), 1000);
        }
    }
}

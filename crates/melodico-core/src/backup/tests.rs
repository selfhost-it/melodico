use std::path::Path;

use sqlx::{Connection, SqliteConnection};
use tokio_util::sync::CancellationToken;

use super::{KEEP_DEFAULT, KEEP_KEY, check, is_snapshot, keep, rotate, snapshot};
use crate::db::testing::temp_db;
use crate::db::{Db, FILE};

async fn set(db: &Db, key: &str, value: &str) {
    sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        key,
        value
    )
    .execute(db.write())
    .await
    .unwrap();
}

/// The setting `key` in the database file `path`.
async fn setting(path: &Path, key: &str) -> Option<String> {
    let mut conn = SqliteConnection::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let value = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", key)
        .fetch_optional(&mut conn)
        .await
        .unwrap();
    conn.close().await.unwrap();
    value
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn snapshot_errors_keep_the_disk_diagnostic_and_hide_the_output_path() {
    let name = "melodico-20261218-0400.db";
    let target = format!("/data/backups/{name}.part");
    let error = super::snapshot_error(name, &target, "disk I/O error");
    assert_eq!(error, format!("backup {name}: disk I/O error"));
    let cause = format!("unable to open database: {target}");
    let error = super::snapshot_error(name, &target, &cause);
    let expected = format!("backup {name}: unable to open database: {name}.part");
    assert_eq!(error, expected);
}

#[tokio::test]
async fn a_snapshot_is_a_sound_copy_of_the_database() {
    let (dir, db) = temp_db().await;
    set(&db, "test.note", "\"before\"").await;
    let backups = dir.path().join("backups");
    let file = snapshot(&db, &backups, KEEP_DEFAULT, &CancellationToken::new())
        .await
        .unwrap();
    let name = file.file_name().unwrap().to_str().unwrap();
    assert!(is_snapshot(name), "{name}");
    check(&file, &CancellationToken::new()).await.unwrap();
    assert_eq!(
        setting(&file, "test.note").await.as_deref(),
        Some("\"before\"")
    );
    assert_eq!(names(&backups), [name], "only the snapshot is left");
}

#[tokio::test]
async fn a_cancelled_snapshot_stops_and_leaves_no_file() {
    let (dir, db) = temp_db().await;
    // Rows enough for the copy to reach the progress handler.
    for i in 0..2000 {
        set(&db, &format!("test.{i}"), "1").await;
    }
    let backups = dir.path().join("backups");
    let cancel = CancellationToken::new();
    cancel.cancel();
    let error = snapshot(&db, &backups, KEEP_DEFAULT, &cancel)
        .await
        .unwrap_err();
    assert!(error.contains("interrupted"), "{error}");
    assert!(names(&backups).is_empty(), "{:?}", names(&backups));
    // The read pool still works: the handler left with its connection.
    let rows = sqlx::query_scalar!("SELECT count(*) FROM settings")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert!(rows >= 2000, "{rows}");
}

#[tokio::test]
async fn only_the_newest_snapshots_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "melodico-20261201-0330.db",
        "melodico-20261202-0330.db",
        "melodico-20261203-0330.db",
        "melodico-20261203-1200.db",
        "melodico-20261130-0330.db.part",
        "pre-migration-1-20261201T000000Z.db",
        "melodico-notes.db",
    ] {
        std::fs::write(dir.path().join(name), b"").unwrap();
    }
    rotate(dir.path(), 2).await.unwrap();
    assert_eq!(
        names(dir.path()),
        [
            "melodico-20261203-0330.db",
            "melodico-20261203-1200.db",
            "melodico-notes.db",
            "pre-migration-1-20261201T000000Z.db",
        ]
    );
}

#[tokio::test]
async fn a_snapshot_restores_the_database() {
    let (dir, db) = temp_db().await;
    set(&db, "test.note", "\"kept\"").await;
    let file = snapshot(
        &db,
        &dir.path().join("backups"),
        KEEP_DEFAULT,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    set(&db, "test.note", "\"lost\"").await;
    // The steps of docs/backup.md: stop, copy the snapshot, delete -wal and -shm, start.
    db.close().await;
    let live = dir.path().join(FILE);
    std::fs::copy(&file, &live).unwrap();
    for suffix in ["-wal", "-shm"] {
        std::fs::remove_file(format!("{}{suffix}", live.display())).ok();
    }
    let db = Db::open(dir.path()).await.unwrap();
    let note = sqlx::query_scalar!("SELECT value FROM settings WHERE key = 'test.note'")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(note, "\"kept\"");
}

#[tokio::test]
async fn a_damaged_copy_fails_the_check() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("melodico-20261201-0330.db");
    std::fs::write(&file, b"not a database, not at all").unwrap();
    let error = check(&file, &CancellationToken::new()).await.unwrap_err();
    assert!(error.contains("melodico-20261201-0330.db"), "{error}");
}

#[tokio::test]
async fn the_setting_tells_how_many_to_keep() {
    let (_dir, db) = temp_db().await;
    assert_eq!(keep(&db).await, KEEP_DEFAULT);
    set(&db, KEEP_KEY, "3").await;
    assert_eq!(keep(&db).await, 3);
    for invalid in ["0", "-1", "2.5", "\"many\""] {
        set(&db, KEEP_KEY, invalid).await;
        assert_eq!(keep(&db).await, KEEP_DEFAULT, "{invalid}");
    }
}

#[test]
fn snapshots_list_only_finished_files_in_utc_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backups");
    assert!(super::snapshots(&path).unwrap().is_empty());
    std::fs::create_dir(&path).unwrap();
    for file in [
        "melodico-20261201-0330.db",
        "melodico-19700101-0001.db",
        "melodico-20261201-0331.db.part",
        "pre-migration-1.db",
        "melodico-20261301-0400.db",
    ] {
        std::fs::write(path.join(file), b"").unwrap();
    }
    std::fs::create_dir(path.join("melodico-20261203-0330.db")).unwrap();
    let list = super::snapshots(&path).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].at, 60);
    assert_eq!(list[1].file, "melodico-20261201-0330.db");
}

#[tokio::test]
async fn inventory_ignores_partial_corrupt_and_deleted_snapshots() {
    let (dir, db) = temp_db().await;
    let backups = dir.path().join("backups");
    let file = snapshot(&db, &backups, 7, &CancellationToken::new())
        .await
        .unwrap();
    let older = backups.join("melodico-20000101-0101.db");
    std::fs::rename(file, &older).unwrap();
    let partial = backups.join("melodico-20000101-0102.db.part");
    std::fs::copy(&older, &partial).unwrap();
    let invalid = backups.join("melodico-20000101-0103.db");
    std::fs::write(&invalid, b"wrong").unwrap();
    let truncated = backups.join("melodico-20000101-0104.db");
    std::fs::copy(&older, &truncated).unwrap();
    std::fs::File::options()
        .write(true)
        .open(truncated)
        .unwrap()
        .set_len(512)
        .unwrap();
    let registry = crate::metrics::metrics();
    let (count, at, size) = super::inventory(&backups).unwrap();
    assert_eq!((count, at), (1, 946_688_460));
    assert_eq!(
        u64::try_from(size).unwrap(),
        older.metadata().unwrap().len()
    );
    assert!(check(&invalid, &CancellationToken::new()).await.is_err());
    let text = registry.render(&db);
    assert!(text.contains(r#"backup_verifications_total{result="corrupt"} "#));
    assert!(!text.contains("melodico-2000"));
    std::fs::remove_file(older).unwrap();
    assert_eq!(super::inventory(&backups).unwrap(), (0, 0, 0));
}

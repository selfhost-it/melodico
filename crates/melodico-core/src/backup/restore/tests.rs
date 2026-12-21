use std::fs;
use std::os::unix::fs::symlink;

use super::{apply_pending, available, valid_name};

const NAME: &str = "melodico-20261218-0400.db";

#[test]
fn only_a_real_snapshot_in_the_backup_directory_is_available() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let backups = data.join("backups");
    fs::create_dir(&backups).unwrap();
    for invalid in [
        "",
        "../melodico.db",
        "/melodico-20261218-0400.db",
        "melodico-20261218-0400.db.part",
        "melodico-20260230-0400.db",
        "melodico-20261218-2400.db",
    ] {
        assert!(!valid_name(invalid), "{invalid}");
    }
    let file = backups.join(NAME);
    let outside = data.join(NAME);
    fs::write(&outside, "outside").unwrap();
    symlink(&outside, &file).unwrap();
    assert!(!available(&backups, NAME));
    assert!(crate::backup::snapshots(&backups).unwrap().is_empty());
}

#[test]
fn listing_and_restore_accept_a_linked_directory_and_hard_linked_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let disk = tempfile::tempdir().unwrap();
    let backups = dir.path().join("backups");
    symlink(disk.path(), &backups).unwrap();
    let original = disk.path().join("original.db");
    fs::write(&original, "backup").unwrap();
    fs::hard_link(&original, backups.join(NAME)).unwrap();

    assert!(available(&backups, NAME));
    let snapshots = crate::backup::snapshots(&backups).unwrap();
    assert_eq!(snapshots.len(), 1);
    assert_eq!(snapshots[0].file, NAME);
}

#[test]
fn only_the_newest_pending_copy_replaces_the_database_once() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    for file in [
        "melodico.db",
        "melodico.db-wal",
        "melodico.db-shm",
        "restore-melodico-20261217-0400.db",
        "restore-melodico-20261219-0400.db.part",
    ] {
        fs::write(data.join(file), "old").unwrap();
    }
    fs::write(data.join(format!("restore-{NAME}")), "new").unwrap();
    assert_eq!(apply_pending(data).as_deref(), Some(NAME));
    assert_eq!(fs::read_to_string(data.join("melodico.db")).unwrap(), "new");
    assert_eq!(fs::read_dir(data).unwrap().count(), 1);
    assert_eq!(apply_pending(data), None);
}

#[test]
fn failed_rename_preserves_the_previous_database_and_journal() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let live = data.join("melodico.db");
    fs::create_dir(&live).unwrap();
    fs::write(live.join("old"), "old").unwrap();
    fs::write(data.join("melodico.db-wal"), "journal").unwrap();
    fs::write(data.join(format!("restore-{NAME}")), "new").unwrap();
    assert_eq!(apply_pending(data), None);
    assert!(data.join(format!("restore-{NAME}.failed")).is_file());
    assert_eq!(fs::read_to_string(live.join("old")).unwrap(), "old");
    assert_eq!(
        fs::read_to_string(data.join("melodico.db-wal")).unwrap(),
        "journal"
    );
    assert_eq!(apply_pending(data), None);
}

#[tokio::test]
async fn a_failed_safety_backup_leaves_nothing_for_the_next_start() {
    use crate::db::testing::temp_db;
    use tokio_util::sync::CancellationToken;

    let (dir, db) = temp_db().await;
    let data = dir.path();
    let backups = data.join("backups");
    let token = CancellationToken::new();
    let file = crate::backup::snapshot(&db, &backups, 7, &token)
        .await
        .unwrap();
    fs::rename(file, backups.join(NAME)).unwrap();
    // A directory in place of a partial backup makes rotation fail.
    fs::create_dir(backups.join(format!("{NAME}.part"))).unwrap();
    let error = super::prepare(&db, &data.join(""), NAME, &token)
        .await
        .unwrap_err();
    assert!(error.contains("current database"), "{error}");
    assert!(error.contains("os error"), "{error}");
    assert!(error.contains(NAME), "{error}");
    assert!(!error.contains('/'), "{error}");
    assert!(!data.join(format!("restore-{NAME}.part")).exists());
    assert_eq!(apply_pending(data), None);
}

#[tokio::test]
async fn a_read_only_backup_folder_does_not_leak_the_sqlite_output_path() {
    use crate::db::testing::temp_db;
    use std::os::unix::fs::PermissionsExt;
    use tokio_util::sync::CancellationToken;

    let (dir, db) = temp_db().await;
    let data = dir.path();
    let backups = data.join("backups");
    let token = CancellationToken::new();
    let file = crate::backup::snapshot(&db, &backups, 7, &token)
        .await
        .unwrap();
    let name = file.file_name().unwrap().to_str().unwrap();
    let permissions = fs::metadata(&backups).unwrap().permissions();
    fs::set_permissions(&backups, fs::Permissions::from_mode(0o555)).unwrap();
    let result = super::prepare(&db, data, name, &token).await;
    fs::set_permissions(&backups, permissions).unwrap();
    let error = result.unwrap_err();
    assert!(
        error.contains("cannot back up the current database"),
        "{error}"
    );
    assert!(error.contains("melodico-"), "{error}");
    assert!(!error.contains('/'), "{error}");
    assert_eq!(apply_pending(data), None);
}

#[tokio::test]
async fn newer_snapshot_reports_the_unknown_migration_and_stays_unapplied() {
    use crate::db::testing::temp_db;
    use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
    use tokio_util::sync::CancellationToken;

    let (dir, db) = temp_db().await;
    let data = dir.path();
    let token = CancellationToken::new();
    let file = crate::backup::snapshot(&db, &data.join("backups"), 7, &token)
        .await
        .unwrap();
    let options = SqliteConnectOptions::new().filename(&file);
    let mut conn = SqliteConnection::connect_with(&options).await.unwrap();
    sqlx::query("UPDATE _sqlx_migrations SET version = 99999 WHERE version = 1")
        .execute(&mut conn)
        .await
        .unwrap();
    conn.close().await.unwrap();

    let name = file.file_name().unwrap().to_str().unwrap();
    let error = super::prepare(&db, &data.join(""), name, &token)
        .await
        .unwrap_err();
    assert!(error.contains("newer melodico"), "{error}");
    assert!(error.contains("unknown migration 99999"), "{error}");
    assert!(error.contains(name), "{error}");
    assert!(!error.contains('/'), "{error}");
    assert_eq!(apply_pending(data), None);
}

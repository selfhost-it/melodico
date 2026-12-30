mod artist_profiles;
mod audiobook_analysis;
mod covers;
mod first_play;
mod scan_refusals;

use std::borrow::Cow;
use std::path::Path;
use std::time::Duration;

use sqlx::migrate::{Migration, MigrationType, Migrator};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, SqlSafeStr, SqlitePool};

use super::MIGRATOR;
use crate::db::testing::{LIBRARY, temp_db};
use crate::db::{Db, FILE};

/// Migrations 1 to `last`, each creating the table `t<version>`.
fn migrations(last: i64) -> Migrator {
    Migrator::with_migrations(
        (1..=last)
            .map(|v| {
                let sql = AssertSqlSafe(format!("CREATE TABLE t{v} (x INTEGER)"));
                Migration::new(
                    v,
                    Cow::Owned(format!("t{v}")),
                    MigrationType::Simple,
                    sql.into_sql_str(),
                    false,
                )
            })
            .collect(),
    )
}

/// The files in `data_dir/backups`.
fn backups(data_dir: &Path) -> Vec<String> {
    std::fs::read_dir(data_dir.join("backups")).map_or_else(
        |_| Vec::new(),
        |entries| {
            entries
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect()
        },
    )
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names
}

async fn tables(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT name FROM sqlite_schema WHERE type = 'table' AND name != '_sqlx_migrations' \
         ORDER BY name",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The migrations recorded as applied.
async fn applied(pool: &SqlitePool) -> usize {
    let versions: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success")
            .fetch_all(pool)
            .await
            .unwrap();
    versions.len()
}

#[tokio::test]
async fn a_new_database_gets_every_migration() {
    let (dir, db) = temp_db().await;
    assert_eq!(applied(db.read()).await, MIGRATOR.iter().count());
    assert_eq!(backups(dir.path()), Vec::<String>::new());
}

#[tokio::test]
async fn an_up_to_date_database_opens_without_a_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    Db::open(dir.path()).await.unwrap().close().await;
    let db = Db::open(dir.path()).await.unwrap();
    assert_eq!(applied(db.read()).await, MIGRATOR.iter().count());
    assert_eq!(backups(dir.path()), Vec::<String>::new());
}

/// A library migrated up to 0022, with the sort keys of before migration 0024.
async fn before_the_sort_keys(data_dir: &Path) -> Db {
    let before = MIGRATOR
        .iter()
        .filter(|m| m.version < 23)
        .cloned()
        .collect();
    let db = Db::open_with(data_dir, &Migrator::with_migrations(before))
        .await
        .unwrap();
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::raw_sql(
        "UPDATE artists SET name = 'Élodie', sort_name = 'élodie' WHERE id = 1;
         UPDATE albums SET title = '🌊 Onde', sort_title = '🌊 onde',
             override_values = '{\"title\":\"🌊 Onde\",\"sort_title\":\"🌊 onde\"}';",
    )
    .execute(db.write())
    .await
    .unwrap();
    db
}

/// Opens the library in `data_dir` and checks that its sort keys are those of migration 0024.
async fn assert_sort_keys_folded(data_dir: &Path) {
    let db = Db::open(data_dir).await.unwrap();
    let keys: (String, String, String, String) = sqlx::query_as(
        "SELECT ar.sort_name, al.sort_title, json_extract(al.override_values, '$.sort_title'),
                (SELECT sort_title FROM tracks WHERE id = 1)
         FROM artists AS ar, albums AS al WHERE ar.id = 1 AND al.id = 1",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    let onde = "#🌊 onde".to_owned();
    assert_eq!(keys, ("elodie".into(), onde.clone(), onde, "one".into()));
    let pending: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sqlite_schema WHERE name = 'sort_keys_pending'")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(pending, 0, "the rewrite is done");
}

#[tokio::test]
async fn the_migration_of_the_sort_keys_folds_the_names_of_the_library() {
    let dir = tempfile::tempdir().unwrap();
    before_the_sort_keys(dir.path()).await.close().await;
    assert_sort_keys_folded(dir.path()).await;
}

#[tokio::test]
async fn a_start_stopped_before_the_sort_keys_are_written_writes_them_at_the_next_one() {
    let dir = tempfile::tempdir().unwrap();
    let db = before_the_sort_keys(dir.path()).await;
    // Migration 0024 applied, and the start stopped before the rewrite.
    MIGRATOR.run(db.write()).await.unwrap();
    db.close().await;
    assert_sort_keys_folded(dir.path()).await;
}

#[tokio::test]
async fn a_start_waits_for_another_process_that_writes_before_the_sort_keys() {
    let dir = tempfile::tempdir().unwrap();
    let db = before_the_sort_keys(dir.path()).await;
    MIGRATOR.run(db.write()).await.unwrap();
    db.close().await;
    let options = SqliteConnectOptions::new().filename(dir.path().join(FILE));
    let other = SqlitePool::connect_with(options).await.unwrap();
    let writing = other.begin_with("BEGIN IMMEDIATE").await.unwrap();
    let mut start = Box::pin(assert_sort_keys_folded(dir.path()));
    tokio::select! {
        () = &mut start => panic!("the start does not wait"),
        () = tokio::time::sleep(Duration::from_millis(500)) => {}
    }
    writing.commit().await.unwrap();
    start.await;
}

#[tokio::test]
async fn a_database_to_migrate_is_saved_first() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open_with(dir.path(), &migrations(1)).await.unwrap();
    sqlx::query("INSERT INTO t1 VALUES (42)")
        .execute(db.write())
        .await
        .unwrap();
    db.close().await;

    let db = Db::open_with(dir.path(), &migrations(2)).await.unwrap();
    assert_eq!(tables(db.read()).await, ["t1", "t2"]);
    let saved = backups(dir.path());
    assert_eq!(saved.len(), 1, "{saved:?}");
    let time = saved[0]
        .strip_prefix("pre-migration-1-")
        .and_then(|rest| rest.strip_suffix(".db"))
        .unwrap_or_else(|| panic!("{saved:?}"));
    assert!(time.len() == 16 && time.ends_with('Z'), "{time}");

    let options = SqliteConnectOptions::new()
        .filename(dir.path().join("backups").join(&saved[0]))
        .read_only(true);
    let snapshot = SqlitePool::connect_with(options).await.unwrap();
    assert_eq!(tables(&snapshot).await, ["t1"]);
    let x: i64 = sqlx::query_scalar("SELECT x FROM t1")
        .fetch_one(&snapshot)
        .await
        .unwrap();
    assert_eq!(x, 42);
}

#[tokio::test]
async fn a_migration_that_fails_at_every_start_keeps_the_first_and_last_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    Db::open_with(dir.path(), &migrations(1))
        .await
        .unwrap()
        .close()
        .await;
    let mut broken = migrations(1).migrations.into_owned();
    let sql = AssertSqlSafe("CREATE TABLE t1 (x INTEGER)").into_sql_str();
    broken.push(Migration::new(
        2,
        Cow::Borrowed("t1 again"),
        MigrationType::Simple,
        sql,
        false,
    ));
    let broken = Migrator::with_migrations(broken);
    // Starts in the same second reuse the snapshot of that second.
    for _ in 0..3 {
        let error = Db::open_with(dir.path(), &broken).await.unwrap_err();
        assert!(error.contains("migration 2"), "{error}");
    }
    let first = sorted(backups(dir.path()))[0].clone();
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    Db::open_with(dir.path(), &broken).await.unwrap_err();
    let middle = sorted(backups(dir.path())).pop().unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    Db::open_with(dir.path(), &broken).await.unwrap_err();
    let saved = sorted(backups(dir.path()));
    assert_eq!(saved.len(), 2, "{saved:?}");
    assert_eq!(saved[0], first);
    assert!(saved[1].starts_with("pre-migration-1-"), "{saved:?}");
    assert_ne!(saved[1], middle);
}

#[tokio::test]
async fn a_database_from_a_newer_melodico_stops_the_start() {
    let dir = tempfile::tempdir().unwrap();
    Db::open_with(dir.path(), &migrations(2))
        .await
        .unwrap()
        .close()
        .await;
    let error = Db::open_with(dir.path(), &migrations(1)).await.unwrap_err();
    assert!(
        error.contains("newer melodico") && error.contains("migration 2"),
        "{error}"
    );
    assert_eq!(backups(dir.path()), Vec::<String>::new());
}

#[tokio::test]
async fn the_base_tables_check_their_values() {
    let (_dir, db) = temp_db().await;
    sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, ?)",
        "scan.time",
        r#""04:00""#
    )
    .execute(db.write())
    .await
    .unwrap();
    let setting = sqlx::query!(
        "SELECT value, updated_at FROM settings WHERE key = ?",
        "scan.time"
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(setting.value, r#""04:00""#);
    assert!(setting.updated_at > 1_700_000_000, "{}", setting.updated_at);
    let not_json = sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, ?)",
        "scan.watch",
        "on"
    )
    .execute(db.write())
    .await;
    assert!(not_json.is_err());

    let id = sqlx::query!(
        "INSERT INTO jobs (kind, triggered_by) VALUES (?, ?)",
        "scan",
        "schedule"
    )
    .execute(db.write())
    .await
    .unwrap()
    .last_insert_rowid();
    let job = sqlx::query!(
        "SELECT state, progress, counters FROM jobs WHERE id = ?",
        id
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(
        (job.state.as_str(), job.progress, job.counters.as_str()),
        ("queued", 0, "{}")
    );
    let unknown_state = sqlx::query!("UPDATE jobs SET state = ? WHERE id = ?", "paused", id)
        .execute(db.write())
        .await;
    assert!(unknown_state.is_err());
}

#[tokio::test]
async fn the_users_keep_their_data_and_a_deleted_id_is_never_given_again() {
    let dir = tempfile::tempdir().unwrap();
    // The database before migration 21, with two users and a session.
    let before: Vec<Migration> = MIGRATOR
        .iter()
        .filter(|m| m.version < 21)
        .cloned()
        .collect();
    let db = Db::open_with(dir.path(), &Migrator::with_migrations(before))
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO users (id, username, display_name, role) VALUES
             (1, 'anna', 'Anna', 'admin'), (2, 'bruno', 'Bruno', 'user'), (3, 'carla', 'Carla', 'user');
         DELETE FROM users WHERE id = 3;
         INSERT INTO sessions (id, user_id, created_at, last_seen_at, expires_at, remember, auth_method)
             VALUES ('s', 2, 0, 0, 0, 0, 'password');",
    )
    .execute(db.write())
    .await
    .unwrap();
    db.close().await;

    let db = Db::open(dir.path()).await.unwrap();
    let sessions = "SELECT count(*) FROM sessions WHERE user_id = 2";
    let count = |sql: &'static str| sqlx::query_scalar::<_, i64>(sql).fetch_one(db.write());
    assert_eq!(
        count(sessions).await.unwrap(),
        1,
        "the rebuild deletes nothing"
    );
    assert_eq!(count("SELECT count(*) FROM users").await.unwrap(), 2);
    assert_eq!(count("PRAGMA foreign_keys").await.unwrap(), 1);
    let create = |name: &'static str| {
        sqlx::query_scalar::<_, i64>(
            "INSERT INTO users (username, display_name) VALUES (?, ?) RETURNING id",
        )
        .bind(name)
        .bind(name)
        .fetch_one(db.write())
    };
    // Id 3 went before the migration, which cannot know it: the next one is 3.
    assert_eq!(create("dario").await.unwrap(), 3);
    sqlx::query("DELETE FROM users WHERE id IN (2, 3)")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(
        count(sessions).await.unwrap(),
        0,
        "the sessions follow their user"
    );
    assert_eq!(create("elena").await.unwrap(), 4);
    db.close().await;
}

#[tokio::test]
async fn existing_audiobooks_keep_file_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let before = MIGRATOR
        .iter()
        .filter(|m| m.version < 30)
        .cloned()
        .collect();
    let db = Db::open_with(dir.path(), &Migrator::with_migrations(before))
        .await
        .unwrap();
    sqlx::query(
        r#"INSERT INTO audiobooks(folder_path,title,kind,duration_ms,authors,year,description)
         VALUES('Book','Book','files',10,'["Ada"]',1980,'Story')"#,
    )
    .execute(db.write())
    .await
    .unwrap();
    MIGRATOR.run(db.write()).await.unwrap();
    let (file, overrides): (String, String) =
        sqlx::query_as("SELECT file_values,override_values FROM audiobooks")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&file).unwrap(),
        serde_json::json!({"authors":["Ada"],"year":1980,"description":"Story"})
    );
    assert_eq!(overrides, "{}");
}

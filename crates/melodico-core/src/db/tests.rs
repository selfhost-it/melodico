mod library;
mod user_data;

use std::path::Path;
use std::time::{Duration, Instant};

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, Connection, SqliteConnection};

use super::FILE;
use super::testing::temp_db;

#[tokio::test]
async fn every_connection_gets_the_pragmas() {
    let (_dir, db) = temp_db().await;
    for (pool, cache_size) in [(db.read(), -2048), (db.write(), -8192)] {
        let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(journal, "wal");
        for (pragma, expected) in [
            ("synchronous", 1),
            ("foreign_keys", 1),
            ("busy_timeout", 5000),
            ("temp_store", 2),
            ("mmap_size", 0),
            ("cache_size", cache_size),
        ] {
            let value: i64 = sqlx::query_scalar(AssertSqlSafe(format!("PRAGMA {pragma}")))
                .fetch_one(pool)
                .await
                .unwrap();
            assert_eq!(value, expected, "{pragma}");
        }
    }
}

#[tokio::test]
async fn only_multi_batch_searches_count_against_the_long_read_limit() {
    let (_dir, db) = temp_db().await;
    let limit = db.large_reads.available_permits();
    assert!(limit > 0 && limit < db.read().options().get_max_connections() as usize);
    for (count, held) in [(20, 0), (513, 1)] {
        let ids = vec![1; count];
        crate::catalog::song_batches(&db, 1, &ids, |_| {
            assert_eq!(db.large_reads.available_permits(), limit - held);
        })
        .await
        .unwrap();
        assert_eq!(db.large_reads.available_permits(), limit);
    }
}

#[tokio::test]
async fn the_read_pool_cannot_write() {
    let (_dir, db) = temp_db().await;
    sqlx::query("CREATE TABLE t (x INTEGER)")
        .execute(db.write())
        .await
        .unwrap();
    let error = sqlx::query("INSERT INTO t VALUES (1)")
        .execute(db.read())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("readonly"), "{error}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fifty_readers_and_four_writers_never_get_busy() {
    let (_dir, db) = temp_db().await;
    sqlx::query("CREATE TABLE t (id INTEGER PRIMARY KEY, v INTEGER NOT NULL)")
        .execute(db.write())
        .await
        .unwrap();
    let until = Instant::now() + Duration::from_secs(2);
    let writing: Vec<_> = (0..4)
        .map(|_| {
            let db = db.clone();
            tokio::spawn(async move {
                let mut writes = 0_i64;
                while Instant::now() < until {
                    let mut tx = db.begin_write().await?;
                    sqlx::query("INSERT INTO t (v) VALUES (?)")
                        .bind(writes)
                        .execute(&mut *tx)
                        .await?;
                    sqlx::query("UPDATE t SET v = v + 1 WHERE id = 1")
                        .execute(&mut *tx)
                        .await?;
                    tx.commit().await?;
                    writes += 1;
                }
                Ok::<_, sqlx::Error>(writes)
            })
        })
        .collect();
    let reading: Vec<_> = (0..50)
        .map(|_| {
            let db = db.clone();
            tokio::spawn(async move {
                let mut reads = 0_i64;
                while Instant::now() < until {
                    let _: i64 = sqlx::query_scalar("SELECT count(*) FROM t")
                        .fetch_one(db.read())
                        .await?;
                    reads += 1;
                }
                Ok::<_, sqlx::Error>(reads)
            })
        })
        .collect();
    let mut writes = 0;
    for writer in writing {
        writes += writer.await.unwrap().expect("no write fails");
    }
    let mut reads = 0;
    for reader in reading {
        reads += reader.await.unwrap().expect("no read fails");
    }
    assert!(writes > 10 && reads > 50, "{writes} writes, {reads} reads");
}

/// The bytes of the WAL of the database in `data_dir`: 0 once a checkpoint truncated it.
fn wal(data_dir: &Path) -> u64 {
    let wal = data_dir.join("melodico.db-wal");
    std::fs::metadata(wal).unwrap().len()
}

/// Waits for a checkpoint, which takes long on a busy machine.
async fn checkpointed(data_dir: &Path) {
    let start = Instant::now();
    while wal(data_dir) > 0 {
        assert!(start.elapsed() < Duration::from_mins(1), "no checkpoint");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn an_idle_database_is_checkpointed() {
    let (dir, db) = temp_db().await;
    sqlx::query("CREATE TABLE t (x INTEGER)")
        .execute(db.write())
        .await
        .unwrap();
    for x in 0..100 {
        sqlx::query("INSERT INTO t VALUES (?)")
            .bind(x)
            .execute(db.write())
            .await
            .unwrap();
    }
    assert!(wal(dir.path()) > 0);
    let checkpoints = tokio::spawn(db.clone().checkpoint_when_idle(Duration::from_millis(50)));
    checkpointed(dir.path()).await;
    checkpoints.abort();
}

#[tokio::test]
async fn a_checkpoint_blocked_by_a_reader_is_tried_again() {
    let (dir, db) = temp_db().await;
    sqlx::query("CREATE TABLE t (x INTEGER)")
        .execute(db.write())
        .await
        .unwrap();
    let mut reading = db.read().begin().await.unwrap();
    let _: i64 = sqlx::query_scalar("SELECT count(*) FROM t")
        .fetch_one(&mut *reading)
        .await
        .unwrap();
    for x in 0..100 {
        sqlx::query("INSERT INTO t VALUES (?)")
            .bind(x)
            .execute(db.write())
            .await
            .unwrap();
    }
    let checkpoints = tokio::spawn(db.clone().checkpoint_when_idle(Duration::from_millis(50)));
    // The first checkpoint waits busy_timeout (5 s) for the reader, then gives up.
    tokio::time::sleep(Duration::from_millis(5500)).await;
    assert!(wal(dir.path()) > 0, "the reader blocks it");
    reading.rollback().await.unwrap();
    checkpointed(dir.path()).await;
    checkpoints.abort();
}

/// Another process writes while a write transaction of melodico is open, as the `sqlite3` of
/// web/tests/server.sh did during the first scan. With a deferred `BEGIN` it wrote between the
/// read and the write of the transaction, which then failed with `SQLITE_BUSY_SNAPSHOT`.
#[tokio::test]
async fn another_process_waits_for_a_write_transaction() {
    let (dir, db) = temp_db().await;
    sqlx::query("CREATE TABLE t (x INTEGER)")
        .execute(db.write())
        .await
        .unwrap();
    let mut tx = db.begin_write().await.unwrap();
    let _: i64 = sqlx::query_scalar("SELECT count(*) FROM t")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    let options = SqliteConnectOptions::new()
        .filename(dir.path().join(FILE))
        .busy_timeout(Duration::from_secs(5));
    let other = tokio::spawn(async move {
        let mut conn = SqliteConnection::connect_with(&options).await?;
        sqlx::query("INSERT INTO t VALUES (2)")
            .execute(&mut conn)
            .await?;
        conn.close().await
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    sqlx::query("INSERT INTO t VALUES (1)")
        .execute(&mut *tx)
        .await
        .expect("the transaction keeps the write lock");
    tx.commit().await.unwrap();
    other
        .await
        .unwrap()
        .expect("the other process writes after");
    let rows: Vec<i64> = sqlx::query_scalar("SELECT x FROM t ORDER BY rowid")
        .fetch_all(db.read())
        .await
        .unwrap();
    assert_eq!(rows, [1, 2]);
}

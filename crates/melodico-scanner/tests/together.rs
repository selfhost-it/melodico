//! A scan and a backup started together while another process writes to the database, as on the
//! first start of the Playwright server (web/tests/server.sh): both end well.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::{Lib, tags};
use melodico_core::backup;
use melodico_core::db::FILE;
use melodico_core::jobs::{Jobs, Trigger};
use melodico_scanner::KIND;
use sqlx::sqlite::{SqliteConnectOptions, SqliteSynchronous};
use sqlx::{Connection, SqliteConnection};

/// The state and error of the job `id` once it has ended.
async fn ended(lib: &Lib, id: i64) -> (String, Option<String>) {
    for _ in 0..3000 {
        let (state, error): (String, Option<String>) =
            sqlx::query_as("SELECT state, error FROM jobs WHERE id = ?")
                .bind(id)
                .fetch_one(lib.db.read())
                .await
                .unwrap();
        if state != "running" {
            return (state, error);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("job {id} still running");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_scan_and_a_backup_end_well_while_another_process_writes() {
    let lib = Lib::new().await;
    for n in 0..20 {
        let path = format!("Album {}/{n:02}.flac", n % 4);
        lib.add(
            &path,
            440,
            1,
            &tags(&format!("Song {n}"), "Lena Varo", "Neve"),
        );
    }
    let scan =
        melodico_scanner::job::job(lib.db.clone(), lib.events.clone(), Some(lib.root.clone()));
    let jobs = Jobs::new(
        lib.db.clone(),
        lib.events.clone(),
        [
            (KIND, scan),
            ("backup", backup::job(lib.db.clone(), lib.data_dir())),
        ],
    )
    .await
    .unwrap();

    // Another process, as the `sqlite3` of web/tests/server.sh: a short write every 20 ms until the jobs end.
    // It commits as the server does (synchronous NORMAL). SQLite polls for a busy lock: with an fsync at every
    // commit and a pause of 1 ms, this writer held the lock almost always on a loaded host, and the scan did not
    // find it free within its busy_timeout.
    let options = SqliteConnectOptions::new()
        .filename(lib.data_dir().join(FILE))
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(Duration::from_secs(5));
    let done = Arc::new(AtomicBool::new(false));
    let other = tokio::spawn({
        let done = done.clone();
        async move {
            let mut conn = SqliteConnection::connect_with(&options).await?;
            let mut writes = 0_i64;
            while !done.load(Ordering::Relaxed) {
                sqlx::query(
                    "INSERT OR REPLACE INTO settings (key, value) VALUES ('test.other', ?)",
                )
                .bind(writes.to_string())
                .execute(&mut conn)
                .await?;
                writes += 1;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            conn.close().await?;
            Ok::<_, sqlx::Error>(writes)
        }
    });

    let scan = jobs.start(KIND, Trigger::Schedule).await.unwrap();
    let backup = jobs.start("backup", Trigger::Schedule).await.unwrap();
    let scanned = ended(&lib, scan).await;
    let backed_up = ended(&lib, backup).await;
    done.store(true, Ordering::Relaxed);
    let writes = other.await.unwrap().expect("the other process writes");
    assert_eq!(scanned, ("done".to_owned(), None), "scan");
    assert_eq!(backed_up, ("done".to_owned(), None), "backup");
    assert!(writes > 0);
    assert_eq!(lib.count("SELECT count(*) FROM tracks").await, 20);
}

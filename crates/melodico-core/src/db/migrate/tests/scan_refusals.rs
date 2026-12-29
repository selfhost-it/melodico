use super::{Db, MIGRATOR, Migrator};

#[tokio::test]
async fn older_scan_jobs_keep_their_state_without_inventing_refusals() {
    let dir = tempfile::tempdir().unwrap();
    let migrations = MIGRATOR
        .iter()
        .filter(|m| m.version < 55)
        .cloned()
        .collect();
    let db = Db::open_with(dir.path(), &Migrator::with_migrations(migrations))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO jobs (kind, state, triggered_by, finished_at, error)
         VALUES ('scan', 'failed', 'schedule', 123, 'older error')",
    )
    .execute(db.write())
    .await
    .unwrap();
    db.close().await;
    let db = Db::open(dir.path()).await.unwrap();
    let row: (String, i64, String, Option<String>) = sqlx::query_as(
        "SELECT state, finished_at, error, scan_refusals FROM jobs WHERE kind = 'scan'",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(row, ("failed".into(), 123, "older error".into(), None));
}

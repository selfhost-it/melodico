use super::*;

#[tokio::test]
async fn wal_growth_checkpoint_removal_and_failed_samples() {
    let (dir, db) = crate::db::testing::temp_db().await;
    let registry = Metrics::new();
    let files = &registry.database.files;
    let size = |file| files.size.get_or_create(&File { file }).get();
    let sample = || registry.sample_database_files(dir.path());
    sample().await;
    assert!(files.last_success.get() > 0);
    let initial = size("db");
    let wal = size("wal");
    assert!(initial > 0 && size("shm") > 0);
    sqlx::query("CREATE TABLE sample AS SELECT zeroblob(524288) AS data")
        .execute(db.write())
        .await
        .unwrap();
    sample().await;
    assert!(size("wal") > wal);
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(db.write())
        .await
        .unwrap();
    sample().await;
    assert!(size("db") > initial);
    assert_eq!(size("wal"), 0);
    db.close().await;
    let sidecar = dir.path().join(format!("{FILE}-wal"));
    assert!(!sidecar.exists());
    sample().await;
    assert_eq!(size("wal"), 0);
    assert_eq!(size("shm"), 0);
    assert!(files.errors.get(&File { file: "wal" }).is_none());
    std::fs::write(&sidecar, b"example").unwrap();
    sample().await;
    std::fs::remove_file(&sidecar).unwrap();
    std::fs::create_dir(sidecar).unwrap();
    files.last_success.set(123);
    sample().await;
    registry
        .sample_database_files(&dir.path().join("gone"))
        .await;
    assert_eq!(size("wal"), 7);
    assert_eq!(files.last_success.get(), 123);
    for file in ["db", "wal"] {
        assert_eq!(files.errors.get_or_create(&File { file }).get(), 1);
    }
}

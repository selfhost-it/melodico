use super::{Outcome, latest, resume, worker::advance};
use melodico_core::{config::media::Reason, db::testing::temp_db};

#[tokio::test]
async fn a_full_disk_preserves_the_cursor_and_only_the_failed_attempt_may_resume() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(
        "INSERT INTO jobs(id,kind,state,triggered_by) VALUES
        (1,'library_transfer','failed','user:1'),(2,'library_transfer','running','user:1');
        INSERT INTO collection_transfer(singleton,job_id,categories,total)
          VALUES(1,1,'[]',2);",
    )
    .execute(db.write())
    .await
    .unwrap();
    assert!(advance(&db, 1, Outcome::Written).await.unwrap());
    assert!(
        !advance(&db, 1, Outcome::Failed(Reason::OutOfSpace))
            .await
            .unwrap()
    );
    let last = latest(&db).await.unwrap().unwrap();
    assert!(last.full);
    assert_eq!((last.written, last.kept, last.failed), (1, 0, 0));
    let mut tx = db.begin_write().await.unwrap();
    assert!(resume(1)(&mut tx, 2).await.unwrap());
    assert!(!resume(1)(&mut tx, 2).await.unwrap());
    tx.commit().await.unwrap();
    assert!(advance(&db, 2, Outcome::Written).await.unwrap());
    let last = latest(&db).await.unwrap().unwrap();
    assert!(!last.full);
    assert_eq!(last.written, last.total);
}

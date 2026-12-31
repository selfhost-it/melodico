use std::sync::Arc;
use std::time::Duration;

use super::*;
use crate::{
    db::testing::temp_db,
    events::Events,
    jobs::{JobFn, Jobs as Workers},
};

#[tokio::test]
async fn completion_does_not_wait_for_a_reader_and_restart_exposes_interruption() {
    let (_dir, db) = temp_db().await;
    let events = Events::default();
    let mut received = events.subscribe();
    let done: JobFn = Arc::new(|_| Box::pin(async { Ok(()) }));
    let wait: JobFn = Arc::new(|job| {
        Box::pin(async move {
            job.cancelled().await;
            Ok(())
        })
    });
    let workers = Workers::new(db.clone(), events, [("backup", wait), ("export", done)])
        .await
        .unwrap();
    let mut readers = Vec::new();
    for _ in 0..db.read().options().get_max_connections() {
        readers.push(db.read().acquire().await.unwrap());
    }
    workers.start("export", Trigger::Schedule).await.unwrap();
    let event = tokio::time::timeout(Duration::from_secs(3), received.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.name, "job.finished");
    drop(readers);
    workers.start("backup", Trigger::Schedule).await.unwrap();
    workers.stop(Duration::from_secs(3)).await;
    let restarted = Metrics::new();
    restarted
        .job_history(&db, ["backup", "export", "scan"].into_iter())
        .await;
    let text = restarted.render(&db);
    for expected in [
        r#"job_interrupted_at_start{kind="backup"} 1"#,
        r#"job_interrupted_at_start{kind="export"} 0"#,
        r#"job_interrupted_at_start{kind="scan"} 0"#,
    ] {
        assert!(text.contains(expected), "missing {expected}");
    }
}

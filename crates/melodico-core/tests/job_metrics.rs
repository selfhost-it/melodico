use std::sync::Arc;
use std::time::Duration;

use melodico_core::{
    db::Db,
    events::Events,
    jobs::{JobFn, Jobs, Trigger},
    metrics::metrics,
};

#[tokio::test]
async fn exits_refusals_and_success_survive_correctly() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    let wait: JobFn = Arc::new(|job| {
        Box::pin(async move {
            job.cancelled().await;
            Ok(())
        })
    });
    let done: JobFn = Arc::new(|_| Box::pin(async { Ok(()) }));
    let panic: JobFn = Arc::new(|_| Box::pin(async { panic!("synthetic panic") }));
    let kinds = [
        ("backup", wait.clone()),
        ("scan", wait),
        ("export", done),
        ("lyrics_batch", panic),
    ];
    let jobs = Jobs::new(db.clone(), Events::default(), kinds.clone())
        .await
        .unwrap();
    let freshness = r#"melodico_job_last_success_timestamp_seconds{kind="export"} "#;
    assert!(metrics().render(&db).contains(&format!("{freshness}0")));
    jobs.start("scan", Trigger::Watcher).await.unwrap();
    assert!(jobs.start("scan", Trigger::Schedule).await.is_err());
    assert!(jobs.cancel("scan").await);
    jobs.start("backup", Trigger::Schedule).await.unwrap();
    jobs.start("export", Trigger::User(123_456)).await.unwrap();
    jobs.start("lyrics_batch", Trigger::User(123_456))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let text = metrics().render(&db);
            if text.contains(r#"job_runs_total{kind="lyrics_batch",result="panic"} 1"#)
                && text.contains(r#"job_runs_total{kind="scan",result="cancelled"} 1"#)
                && !text.contains(&format!("{freshness}0"))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    jobs.stop(Duration::from_secs(2)).await;
    let text = metrics().render(&db);
    for line in [
        r#"jobs_active{kind="backup"} 0"#,
        r#"job_runs_total{kind="backup",result="shutdown"} 1"#,
        r#"job_runs_total{kind="export",result="ok"} 1"#,
        r#"job_rejections_total{kind="scan",reason="duplicate"} 1"#,
        r#"job_starts_total{kind="scan",origin="watcher"} 1"#,
        r#"jobs_failed_total{kind="lyrics_batch"} 1"#,
        r#"job_schedule_enabled{kind="scan"} 0"#,
    ] {
        assert!(text.contains(line), "missing {line}");
    }
    let last = text
        .lines()
        .find(|line| line.starts_with(freshness))
        .unwrap();
    sqlx::query("UPDATE jobs SET finished_at = 456 WHERE kind = 'export'")
        .execute(db.write())
        .await
        .unwrap();
    Jobs::new(db.clone(), Events::default(), kinds)
        .await
        .unwrap();
    let restarted = metrics().render(&db);
    assert!(!restarted.contains(last));
    assert!(restarted.contains(&format!("{freshness}456")));
}

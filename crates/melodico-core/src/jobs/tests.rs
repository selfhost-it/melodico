use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{INTERRUPTED, Job, JobFn, Jobs, Progress, StartError, Trigger};
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::events::Events;

/// Work that runs until it is cancelled.
fn until_cancelled() -> JobFn {
    Arc::new(|job: Job| {
        Box::pin(async move {
            job.cancelled().await;
            Ok(())
        })
    })
}

/// Work that reports `progress`, then runs until it is cancelled.
fn reports(progress: Progress) -> JobFn {
    Arc::new(move |job: Job| {
        let progress = progress.clone();
        Box::pin(async move {
            job.report(progress);
            job.cancelled().await;
            Ok(())
        })
    })
}

async fn jobs(db: &Db, kinds: Vec<(&'static str, JobFn)>) -> Jobs {
    Jobs::new(db.clone(), Events::default(), kinds)
        .await
        .expect("the jobs")
}

/// The state and error of the job `id` once it has ended.
async fn ended(db: &Db, id: i64) -> (String, Option<String>) {
    for _ in 0..500 {
        let row = sqlx::query!("SELECT state, error FROM jobs WHERE id = ?", id)
            .fetch_one(db.read())
            .await
            .expect("the job");
        if row.state != "running" {
            return (row.state, row.error);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("job {id} is still running");
}

#[tokio::test]
async fn a_job_gets_its_parameters() {
    let (_dir, db) = temp_db().await;
    let echo: JobFn = Arc::new(|job: Job| {
        let params = job.params().to_string();
        Box::pin(async move { Err(params) })
    });
    let jobs = jobs(&db, vec![("scan", echo)]).await;
    let folders = serde_json::json!({"folders": ["A"]});
    let id = jobs
        .start_with("scan", Trigger::Watcher, folders)
        .await
        .expect("a scan");
    let error = Some(r#"{"folders":["A"]}"#.to_owned());
    assert_eq!(ended(&db, id).await, ("failed".to_owned(), error));
    let trigger = sqlx::query_scalar!("SELECT triggered_by FROM jobs WHERE id = ?", id)
        .fetch_one(db.read())
        .await
        .expect("the job");
    assert_eq!(trigger, "watcher");
    let id = jobs.start("scan", Trigger::Schedule).await.expect("a scan");
    assert_eq!(ended(&db, id).await.1.as_deref(), Some("null"));
}

#[tokio::test]
async fn one_job_of_a_kind_runs_at_a_time() {
    let (_dir, db) = temp_db().await;
    let jobs = jobs(
        &db,
        vec![("scan", until_cancelled()), ("backup", until_cancelled())],
    )
    .await;
    let scan = jobs.start("scan", Trigger::User(1)).await.expect("a scan");
    assert_eq!(
        jobs.start("scan", Trigger::Schedule).await,
        Err(StartError::AlreadyRunning(scan))
    );
    let backup = jobs
        .start("backup", Trigger::Schedule)
        .await
        .expect("another kind runs");
    assert!(jobs.cancel("scan").await);
    assert_eq!(ended(&db, scan).await, ("cancelled".to_owned(), None));
    let again = jobs
        .start("scan", Trigger::Schedule)
        .await
        .expect("a scan after the first");
    assert!(again > backup);
    let rows = sqlx::query!("SELECT kind, triggered_by FROM jobs ORDER BY id")
        .fetch_all(db.read())
        .await
        .unwrap();
    let rows: Vec<_> = rows
        .iter()
        .map(|r| (r.kind.as_str(), r.triggered_by.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("scan", "user:1"),
            ("backup", "schedule"),
            ("scan", "schedule")
        ]
    );
    assert_eq!(
        jobs.start("radio", Trigger::Schedule).await,
        Err(StartError::Unknown)
    );
    assert!(!jobs.cancel("radio").await);
}

#[tokio::test]
async fn a_job_ends_done_failed_or_cancelled() {
    let (_dir, db) = temp_db().await;
    let done: JobFn = Arc::new(|_| Box::pin(async { Ok(()) }));
    let failed: JobFn = Arc::new(|_| Box::pin(async { Err("no music folder".to_owned()) }));
    let panics: JobFn = Arc::new(|_| Box::pin(async { panic!("a bug in the work") }));
    let jobs = jobs(
        &db,
        vec![("done", done), ("failed", failed), ("panics", panics)],
    )
    .await;
    for (kind, state, error) in [
        ("done", "done", None),
        ("failed", "failed", Some("no music folder")),
        ("panics", "failed", Some("the job stopped unexpectedly")),
    ] {
        let id = jobs.start(kind, Trigger::Schedule).await.expect("a job");
        let (got, got_error) = ended(&db, id).await;
        assert_eq!(
            (got.as_str(), got_error.as_deref()),
            (state, error),
            "{kind}"
        );
    }
}

#[tokio::test]
async fn the_progress_is_saved() {
    let (_dir, db) = temp_db().await;
    let progress = Progress {
        percent: 42,
        message: Some("Artist/Album".to_owned()),
        counters: [("new_albums".to_owned(), 3)].into(),
    };
    let jobs = jobs(&db, vec![("scan", reports(progress))]).await;
    let id = jobs.start("scan", Trigger::Schedule).await.expect("a scan");
    let mut saved = None;
    for _ in 0..100 {
        let row = sqlx::query!(
            "SELECT progress, message, counters FROM jobs WHERE id = ?",
            id
        )
        .fetch_one(db.read())
        .await
        .unwrap();
        if row.progress == 42 {
            saved = Some((row.message, row.counters));
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let (message, counters) = saved.expect("the progress is saved within a second");
    assert_eq!(message.as_deref(), Some("Artist/Album"));
    assert_eq!(counters, r#"{"new_albums":3}"#);
    jobs.cancel("scan").await;
    ended(&db, id).await;
}

#[tokio::test]
async fn jobs_interrupted_by_a_restart_are_failed() {
    let (_dir, db) = temp_db().await;
    sqlx::query!(
        "INSERT INTO jobs (kind, state, triggered_by) VALUES
         ('scan', 'running', 'schedule'), ('backup', 'queued', 'schedule'),
         ('radio', 'done', 'schedule')"
    )
    .execute(db.write())
    .await
    .unwrap();
    let jobs = jobs(&db, vec![("scan", until_cancelled())]).await;
    let rows = sqlx::query!("SELECT state, error, finished_at FROM jobs ORDER BY id")
        .fetch_all(db.read())
        .await
        .unwrap();
    let rows: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.state.as_str(),
                r.error.as_deref(),
                r.finished_at.is_some(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("failed", Some(INTERRUPTED), true),
            ("failed", Some(INTERRUPTED), true),
            ("done", None, false),
        ]
    );
    let id = jobs
        .start("scan", Trigger::Schedule)
        .await
        .expect("a new scan starts");
    jobs.cancel("scan").await;
    ended(&db, id).await;
}

#[tokio::test]
async fn progress_is_published_within_1_s_and_at_most_4_times_a_second() {
    let (_dir, db) = temp_db().await;
    let events = Events::default();
    let mut received = events.subscribe();
    let steady: JobFn = Arc::new(|job: Job| {
        Box::pin(async move {
            for percent in 1..=100 {
                job.report(Progress {
                    percent,
                    ..Progress::default()
                });
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            Ok(())
        })
    });
    let jobs = Jobs::new(db.clone(), events, [("scan", steady)])
        .await
        .expect("the jobs");
    let start = Instant::now();
    let id = jobs.start("scan", Trigger::User(1)).await.expect("a scan");
    let mut progress = Vec::new();
    let end = loop {
        let event = tokio::time::timeout(Duration::from_secs(5), received.recv())
            .await
            .expect("an event in time")
            .expect("the events go on");
        let data: serde_json::Value = serde_json::from_str(&event.data).unwrap();
        match event.name {
            "job.progress" => progress.push((Instant::now(), data)),
            "job.finished" => break data,
            other => panic!("unexpected event {other}"),
        }
    };
    let first = progress.first().expect("progress events").0 - start;
    assert!(
        first < Duration::from_secs(1),
        "first event after {first:?}"
    );
    // The work reports all the time: each gap is how late the progress reaches the clients.
    for pair in progress.windows(2) {
        let gap = pair[1].0 - pair[0].0;
        assert!(
            gap >= Duration::from_millis(200) && gap < Duration::from_secs(1),
            "{gap:?} between two events"
        );
    }
    let (_, last) = progress.last().expect("progress events");
    assert_eq!(last["percent"], 100);
    assert_eq!(last["kind"], "scan");
    assert_eq!(
        end,
        serde_json::json!({ "id": id, "kind": "scan", "state": "done", "error": null })
    );
}

#[tokio::test]
async fn stop_ends_the_running_jobs_as_interrupted() {
    let (_dir, db) = temp_db().await;
    let jobs = jobs(&db, vec![("scan", until_cancelled())]).await;
    let id = jobs.start("scan", Trigger::Schedule).await.expect("a scan");
    jobs.stop(Duration::from_secs(5)).await;
    assert_eq!(
        ended(&db, id).await,
        ("failed".to_owned(), Some(INTERRUPTED.to_owned()))
    );
}

#[tokio::test]
async fn a_panic_while_the_work_starts_fails_the_job() {
    let (_dir, db) = temp_db().await;
    let broken: JobFn = Arc::new(|_: Job| panic!("no work"));
    let jobs = jobs(&db, vec![("scan", broken)]).await;
    let id = jobs.start("scan", Trigger::Schedule).await.expect("a scan");
    let (state, _) = ended(&db, id).await;
    assert_eq!(state, "failed");
    jobs.start("scan", Trigger::Schedule)
        .await
        .expect("the kind is free again");
}

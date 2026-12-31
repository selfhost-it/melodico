//! A job from start to end: its work, its progress, its final state.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use super::{INTERRUPTED, Job, JobFn, Jobs, Progress};
use crate::events::Audience;
use crate::metrics::metrics;

/// The shortest time between two saves of the progress: at most 4 a second.
const REPORT_INTERVAL: Duration = Duration::from_millis(250);

/// Runs `work` as the job `id` of `kind`, with its token and its parameters, then saves how it
/// ended.
pub(super) async fn run(
    jobs: Jobs,
    kind: &'static str,
    id: i64,
    (cancel, params): (CancellationToken, Value),
    trigger: super::Trigger,
    work: JobFn,
) {
    let measurement = metrics().job_started(kind, trigger);
    let (progress, updates) = watch::channel(Progress::default());
    let reporter = tokio::spawn(report(jobs.clone(), kind, id, updates));
    let job = Job {
        id,
        cancel: cancel.clone(),
        progress,
        params,
    };
    // A task of its own, so that a panic of the work, even while it starts, fails the job instead
    // of leaving it running.
    let outcome = tokio::spawn(async move { work(job).await }).await;
    // Taken now: a cancel that comes once the work has ended does not change how it ended.
    let cancelled = cancel.is_cancelled();
    if let Some(measurement) = measurement {
        measurement.finish(match &outcome {
            _ if cancelled && jobs.0.shutdown.is_cancelled() => "shutdown",
            _ if cancelled => "cancelled",
            Ok(Ok(())) => "ok",
            Ok(Err(_)) => "failed",
            Err(_) => "panic",
        });
    }
    reporter.await.ok();
    let (state, error) = match outcome {
        _ if cancelled && jobs.0.shutdown.is_cancelled() => {
            ("failed", Some(INTERRUPTED.to_owned()))
        }
        _ if cancelled => ("cancelled", None),
        Ok(Ok(())) => ("done", None),
        Ok(Err(error)) => ("failed", Some(error)),
        Err(_) => ("failed", Some("the job stopped unexpectedly".to_owned())),
    };
    jobs.0.running.lock().await.remove(kind);
    if state == "failed" {
        metrics().job_failed(kind);
    }
    let saved = sqlx::query_scalar::<_, i64>(
        "UPDATE jobs SET state = ?, error = ?, finished_at = unixepoch() WHERE id = ? RETURNING finished_at",
    )
    .bind(state)
    .bind(&error)
    .bind(id)
    .fetch_one(jobs.0.db.write())
    .await;
    match saved {
        Ok(timestamp) if state == "done" => metrics().job_success(kind, timestamp),
        Ok(_) => {}
        Err(e) => tracing::error!(job = id, kind, error = %e, "cannot save the end of the job"),
    }
    let end = json!({ "id": id, "kind": kind, "state": state, "error": error });
    jobs.0.events.publish("job.finished", Audience::All, &end);
    if let Some(error) = &error {
        tracing::warn!(job = id, kind, state, error, "job ended");
    } else {
        tracing::info!(job = id, kind, state, "job ended");
    }
}

/// Saves and publishes the progress of the job `id` as it changes, at most once per
/// [`REPORT_INTERVAL`], until the work ends; the latest progress always is.
async fn report(jobs: Jobs, kind: &'static str, id: i64, mut updates: watch::Receiver<Progress>) {
    while updates.changed().await.is_ok() {
        let progress = updates.borrow_and_update().clone();
        let percent = progress.percent.min(100);
        let counters = serde_json::to_string(&progress.counters).expect("counters serialize");
        let saved = sqlx::query!(
            "UPDATE jobs SET progress = ?, message = ?, counters = ? WHERE id = ?",
            percent,
            progress.message,
            counters,
            id
        )
        .execute(jobs.0.db.write())
        .await;
        if let Err(e) = saved {
            tracing::warn!(job = id, error = %e, "cannot save the progress of the job");
        }
        let progress = json!({
            "id": id,
            "kind": kind,
            "percent": percent,
            "message": progress.message,
            "counters": progress.counters,
        });
        jobs.0
            .events
            .publish("job.progress", Audience::All, &progress);
        tokio::time::sleep(REPORT_INTERVAL).await;
    }
}

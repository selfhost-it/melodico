use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{
    counter::Counter,
    family::Family,
    gauge::Gauge,
    histogram::{Histogram, exponential_buckets},
};
use prometheus_client::registry::Unit;

use super::{Domain, JOBS, Kind, Metrics};
use crate::db::Db;
use crate::jobs::Trigger;

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Outcome {
    kind: &'static str,
    result: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Rejection {
    kind: &'static str,
    reason: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Start {
    kind: &'static str,
    origin: &'static str,
}

pub(super) struct Jobs {
    active: Family<Kind, Gauge>,
    duration: Family<Kind, Histogram>,
    starts: Family<Start, Counter>,
    runs: Family<Outcome, Counter>,
    rejections: Family<Rejection, Counter>,
    last_success: Family<Kind, Gauge>,
    schedule: Family<Kind, Gauge>,
    interrupted: Family<Kind, Gauge>,
}

impl Jobs {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let jobs = Self {
            active: Family::default(),
            duration: Family::<Kind, Histogram>::new_with_constructor(|| {
                Histogram::new(exponential_buckets(0.1, 2.0, 15))
            }),
            starts: Family::default(),
            runs: Family::default(),
            rejections: Family::default(),
            last_success: Family::default(),
            schedule: Family::default(),
            interrupted: Family::default(),
        };
        registry.register(
            "jobs_active",
            "Background workers currently running",
            jobs.active.clone(),
        );
        registry.register_with_unit(
            "job_duration",
            "Background worker elapsed time",
            Unit::Seconds,
            jobs.duration.clone(),
        );
        registry.register(
            "job_starts",
            "Background worker starts by trigger",
            jobs.starts.clone(),
        );
        registry.register(
            "job_runs",
            "Background worker exits by outcome",
            jobs.runs.clone(),
        );
        registry.register(
            "job_rejections",
            "Job requests refused before worker entry",
            jobs.rejections.clone(),
        );
        registry.register_with_unit(
            "job_last_success_timestamp",
            "Last persisted successful job since the Unix epoch",
            Unit::Seconds,
            jobs.last_success.clone(),
        );
        registry.register(
            "job_schedule_enabled",
            "Timed job schedule enabled",
            jobs.schedule.clone(),
        );
        registry.register(
            "job_interrupted_at_start",
            "At startup the latest persisted job was interrupted",
            jobs.interrupted.clone(),
        );
        jobs
    }
}

impl Metrics {
    /// One history read at startup. Failed reads leave the freshness gauge absent.
    pub(crate) async fn job_history(&self, db: &Db, kinds: impl Iterator<Item = &'static str>) {
        let rows: sqlx::Result<Vec<(String,i64,bool)>> = sqlx::query_as(
            "WITH history AS (
                SELECT kind,max(id) AS latest,coalesce(max(finished_at) FILTER(WHERE state='done'),0) AS success
                FROM jobs GROUP BY kind
            )
            SELECT h.kind,h.success,j.state='failed' AND j.error IS ?
            FROM history h JOIN jobs j ON j.id=h.latest"
        ).bind(crate::jobs::INTERRUPTED).fetch_all(db.read()).await;
        let jobs = &self.library.jobs;
        for kind in kinds.filter(|k| JOBS.contains(k)) {
            let label = Kind { kind };
            jobs.active.get_or_create(&label).set(0);
            jobs.schedule.get_or_create(&label).set(0);
            if let Ok(rows) = &rows {
                let (timestamp, interrupted) = rows
                    .iter()
                    .find(|(k, _, _)| k == kind)
                    .map_or((0, false), |(_, t, interrupted)| (*t, *interrupted));
                jobs.interrupted
                    .get_or_create(&label)
                    .set(i64::from(interrupted));
                jobs.last_success.get_or_create(&label).set(timestamp);
            }
        }
    }

    pub(crate) fn scheduled(&self, kind: &'static str, enabled: bool) {
        if JOBS.contains(&kind) {
            self.library
                .jobs
                .schedule
                .get_or_create(&Kind { kind })
                .set(i64::from(enabled));
        }
    }

    pub(crate) fn job_success(&self, kind: &'static str, timestamp: i64) {
        if JOBS.contains(&kind) {
            self.library
                .jobs
                .last_success
                .get_or_create(&Kind { kind })
                .set(timestamp);
        }
    }

    pub(crate) fn job_rejected(&self, kind: &str, reason: &'static str) {
        if let Some(kind) = JOBS.into_iter().find(|&known| known == kind) {
            self.library
                .jobs
                .rejections
                .get_or_create(&Rejection { kind, reason })
                .inc();
        }
    }

    pub(crate) fn job_started(&self, kind: &'static str, trigger: Trigger) -> Option<Running<'_>> {
        if !JOBS.contains(&kind) {
            return None;
        }
        let origin = match trigger {
            Trigger::User(_) | Trigger::Folder(_) => "manual",
            Trigger::Schedule => "scheduled",
            Trigger::Watcher => "watcher",
        };
        let jobs = &self.library.jobs;
        jobs.starts.get_or_create(&Start { kind, origin }).inc();
        jobs.active.get_or_create(&Kind { kind }).inc();
        Some(Running {
            jobs,
            kind,
            start: Instant::now(),
            result: "shutdown",
        })
    }
}

pub(crate) struct Running<'a> {
    jobs: &'a Jobs,
    start: Instant,
    kind: &'static str,
    result: &'static str,
}

impl Running<'_> {
    pub(crate) fn finish(mut self, result: &'static str) {
        self.result = result;
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let label = Kind { kind: self.kind };
        self.jobs
            .duration
            .get_or_create(&label)
            .observe(self.start.elapsed().as_secs_f64());
        self.jobs
            .runs
            .get_or_create(&Outcome {
                kind: self.kind,
                result: self.result,
            })
            .inc();
        self.jobs.active.get_or_create(&label).dec();
    }
}

#[cfg(test)]
mod tests;

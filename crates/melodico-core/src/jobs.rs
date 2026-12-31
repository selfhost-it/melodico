//! Background jobs: scans, imports, radio catalog updates and backups. One job of each kind runs
//! at a time; each job leaves a row in `jobs` with its state and progress, and can be cancelled.

mod run;
pub mod schedule;

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tokio::sync::{Mutex, watch};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::db::Db;
use crate::events::Events;
use crate::metrics::metrics;

/// The error of the jobs that a stop of the server interrupted.
pub const INTERRUPTED: &str = "interrupted by a restart";

/// What the work of a job returns: an error message makes the job `failed`.
pub type JobFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;
/// The work of a kind of job.
pub type JobFn = Arc<dyn Fn(Job) -> JobFuture + Send + Sync>;

/// Initialize durable work in the transaction that registers its job.
/// Refusing the request rolls back both the job and its configuration.
pub type Prepare = Box<
    dyn for<'a> FnOnce(
            &'a mut sqlx::SqliteConnection,
            i64,
        ) -> Pin<Box<dyn Future<Output = sqlx::Result<bool>> + Send + 'a>>
        + Send,
>;

/// The jobs. Clones share them.
#[derive(Clone)]
pub struct Jobs(Arc<Inner>);

struct Inner {
    db: Db,
    events: Events,
    kinds: HashMap<&'static str, JobFn>,
    /// The job running for each kind.
    running: Mutex<HashMap<&'static str, Running>>,
    /// The tasks of the jobs, to wait for them at shutdown.
    tasks: TaskTracker,
    /// Cancelled at shutdown: the jobs it stops end `failed` with [`INTERRUPTED`].
    shutdown: CancellationToken,
}

struct Running {
    id: i64,
    cancel: CancellationToken,
}

/// Who started a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    User(i64),
    /// A user asked for one folder only: "Riscansiona cartella", a partial scan.
    Folder(i64),
    Schedule,
    /// The file watcher of the music folder.
    Watcher,
}
impl fmt::Display for Trigger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Trigger::User(id) => write!(f, "user:{id}"),
            Trigger::Folder(id) => write!(f, "user:{id}:folder"),
            Trigger::Schedule => f.write_str("schedule"),
            Trigger::Watcher => f.write_str("watcher"),
        }
    }
}

/// Why a job did not start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// No work is registered for the kind.
    Unknown,
    /// The job with this id is running.
    AlreadyRunning(i64),
    Db(String),
}

/// The progress of a job, as the UI shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Progress {
    /// 0 to 100.
    pub percent: u8,
    pub message: Option<String>,
    pub counters: BTreeMap<String, u64>,
}

/// A running job, given to its work.
pub struct Job {
    id: i64,
    cancel: CancellationToken,
    progress: watch::Sender<Progress>,
    params: Value,
}

impl Jobs {
    /// The jobs, with the work of each kind. Their progress and end go to `events` as
    /// `job.progress` and `job.finished`. Jobs that a stop of the server left `queued` or
    /// `running` become `failed` with the error [`INTERRUPTED`].
    pub async fn new(
        db: Db,
        events: Events,
        kinds: impl IntoIterator<Item = (&'static str, JobFn)>,
    ) -> Result<Self, String> {
        let interrupted = sqlx::query!(
            "UPDATE jobs SET state = 'failed', error = ?, finished_at = unixepoch()
             WHERE state IN ('queued', 'running')",
            INTERRUPTED
        )
        .execute(db.write())
        .await
        .map_err(|e| format!("jobs: {e}"))?
        .rows_affected();
        if interrupted > 0 {
            tracing::warn!(
                jobs = interrupted,
                "jobs interrupted by the restart are failed"
            );
        }
        let kinds: HashMap<_, _> = kinds.into_iter().collect();
        metrics().job_history(&db, kinds.keys().copied()).await;
        Ok(Self(Arc::new(Inner {
            db,
            events,
            kinds,
            running: Mutex::default(),
            tasks: TaskTracker::new(),
            shutdown: CancellationToken::new(),
        })))
    }

    /// Starts a job of `kind` and returns its id, unless one is running.
    pub async fn start(&self, kind: &str, trigger: Trigger) -> Result<i64, StartError> {
        self.start_with(kind, trigger, Value::Null).await
    }

    /// Starts a job of `kind` with `params` for its work ([`Job::params`]), unless one is running.
    pub async fn start_with(
        &self,
        kind: &str,
        trigger: Trigger,
        params: Value,
    ) -> Result<i64, StartError> {
        self.start_prepared(kind, trigger, params, None).await
    }

    pub async fn start_prepared(
        &self,
        kind: &str,
        trigger: Trigger,
        params: Value,
        prepare: Option<Prepare>,
    ) -> Result<i64, StartError> {
        let Some((&kind, work)) = self.0.kinds.get_key_value(kind) else {
            metrics().job_rejected(kind, "disabled");
            return Err(StartError::Unknown);
        };
        let mut running = self.0.running.lock().await;
        // Restore takes a safety snapshot. It shares the backup job's temporary files
        // and rotation, so neither job may start while the other is running.
        let conflicts = match kind {
            "restore" => "backup",
            "backup" => "restore",
            _ => kind,
        };
        if let Some(job) = running.get(kind).or_else(|| running.get(conflicts)) {
            metrics().job_rejected(
                kind,
                if running.contains_key(kind) {
                    "duplicate"
                } else {
                    "busy"
                },
            );
            return Err(StartError::AlreadyRunning(job.id));
        }
        let origin = trigger;
        let trigger = trigger.to_string();
        let fail = |e: sqlx::Error| {
            metrics().job_rejected(kind, "other");
            StartError::Db(e.to_string())
        };
        let mut tx = self.0.db.begin_write().await.map_err(fail)?;
        let id = sqlx::query_scalar!(
            "INSERT INTO jobs (kind, state, started_at, triggered_by)
             VALUES (?, 'running', unixepoch(), ?) RETURNING id",
            kind,
            trigger
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(fail)?;
        if let Some(prepare) = prepare
            && !prepare(&mut tx, id).await.map_err(fail)?
        {
            metrics().job_rejected(kind, "other");
            return Err(StartError::Unknown);
        }
        tx.commit().await.map_err(fail)?;
        let cancel = CancellationToken::new();
        running.insert(
            kind,
            Running {
                id,
                cancel: cancel.clone(),
            },
        );
        self.0.tasks.spawn(run::run(
            self.clone(),
            kind,
            id,
            (cancel, params),
            origin,
            work.clone(),
        ));
        Ok(id)
    }

    /// Asks the running jobs to stop and waits for them to end, at most `wait`: at shutdown,
    /// before the database closes. They end `failed` with [`INTERRUPTED`]; a job still running
    /// then fails so at the next start.
    pub async fn stop(&self, wait: Duration) {
        self.0.shutdown.cancel();
        for job in self.0.running.lock().await.values() {
            job.cancel.cancel();
        }
        self.0.tasks.close();
        if tokio::time::timeout(wait, self.0.tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!("jobs still running at shutdown");
        }
    }

    /// Asks the running job of `kind` to stop. False if none is running.
    pub async fn cancel(&self, kind: &str) -> bool {
        self.cancel_if(kind, None).await
    }

    /// Reject a stale stop request instead of cancelling a newer attempt.
    pub async fn cancel_if(&self, kind: &str, id: Option<i64>) -> bool {
        let running = self.0.running.lock().await;
        running
            .get(kind)
            .filter(|job| id.is_none_or(|id| id == job.id))
            .inspect(|job| job.cancel.cancel())
            .is_some()
    }
}

impl Job {
    pub fn id(&self) -> i64 {
        self.id
    }

    /// What the job was started with: `null` unless [`Jobs::start_with`] gave more.
    pub fn params(&self) -> &Value {
        &self.params
    }

    /// True once the job was asked to stop: the work returns as soon as it can.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// The token of the job, for work that hands the stop on, such as a progress handler of SQLite.
    pub fn token(&self) -> CancellationToken {
        self.cancel.clone()
    }

    /// Completes when the job is asked to stop.
    pub async fn cancelled(&self) {
        self.cancel.cancelled().await;
    }

    /// The progress so far. It is saved and published at most 4 times a second; the latest
    /// always is.
    pub fn report(&self, progress: Progress) {
        self.progress.send_replace(progress);
    }
}

/// When the last job of `kind` that ended well finished, in seconds since 1970; None before the
/// first.
pub async fn last_done(db: &Db, kind: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar!(
        r#"SELECT max(finished_at) AS "last?: i64" FROM jobs WHERE kind = ? AND state = 'done'"#,
        kind
    )
    .fetch_one(db.read())
    .await
}

/// A restore whose completion event may have been lost during a disconnect.
#[derive(Serialize, utoipa::ToSchema)]
pub struct RestoreStatus {
    pub id: i64,
    pub state: String,
    pub error: Option<String>,
}

/// Read only the requested restore, even if a different job has since started.
pub async fn restore_status(db: &Db, id: i64) -> sqlx::Result<Option<RestoreStatus>> {
    sqlx::query_as!(
        RestoreStatus,
        r#"SELECT id AS "id!", state, error FROM jobs WHERE kind = 'restore' AND id = ?"#,
        id
    )
    .fetch_optional(db.read())
    .await
}

/// A job running now, for a page that has seen no `job.progress` of it yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = RunningJob)]
pub struct Current {
    pub id: i64,
    /// 0 to 100, as saved by the last progress.
    pub percent: i64,
    pub counters: BTreeMap<String, u64>,
}

/// The job of `kind` running now; None when none runs.
pub async fn current(db: &Db, kind: &str) -> sqlx::Result<Option<Current>> {
    let row = sqlx::query!(
        r#"SELECT id AS "id!", progress, counters FROM jobs
           WHERE kind = ? AND state = 'running' ORDER BY id DESC LIMIT 1"#,
        kind
    )
    .fetch_optional(db.read())
    .await?;
    Ok(row.map(|row| Current {
        id: row.id,
        percent: row.progress,
        counters: serde_json::from_str(&row.counters).unwrap_or_default(),
    }))
}

#[cfg(test)]
mod tests;

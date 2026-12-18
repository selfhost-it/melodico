//! The job `scan`: a scan of the whole music folder, from an admin ("Scansiona ora"),
//! the schedule or the start, or of some folders, from the file watcher. Its progress and counters
//! go to the clients as `job.progress`; cancelling it stops it between batches. See docs/scan.md.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use melodico_core::db::Db;
use melodico_core::events::Events;
use melodico_core::jobs::{Job, JobFn};
use melodico_core::metrics::metrics;
use serde::Serialize;
use serde_json::Value;

use crate::audiobooks;
use crate::scan::{Report, ScanError, scan_with};
use crate::scope::Scope;

/// The kind of the job.
pub const KIND: &str = "scan";

/// The work of the job `scan` in `music_dir`. Its parameters are `{"folders": [...]}` for a
/// partial scan, relative to the music folder; anything else scans the whole folder.
pub fn job(db: Db, events: Events, music_dir: Option<PathBuf>) -> JobFn {
    with_audiobooks(db, events, music_dir, None)
}

/// Runs a full scan for both configured roots. A folder scan still targets only the music root;
/// the audiobook watcher targets only its own root with the same serialized scan job.
pub fn with_audiobooks(
    db: Db,
    events: Events,
    music_dir: Option<PathBuf>,
    books: Option<(PathBuf, PathBuf)>,
) -> JobFn {
    let books = books.map(|(root, ffprobe)| (Arc::<Path>::from(root), Arc::<Path>::from(ffprobe)));
    Arc::new(move |job: Job| {
        let (db, events, music_dir, books) =
            (db.clone(), events.clone(), music_dir.clone(), books.clone());
        Box::pin(async move {
            let only_books = job.params().get("audiobooks").and_then(Value::as_bool) == Some(true);
            let scope = scope_of(job.params());
            let scoped = job.params().get("folders").is_some();
            let mut result = Ok(());
            if !only_books && let Some(music_dir) = music_dir.as_deref() {
                result = music(&db, &events, music_dir, &scope, &job).await;
            }
            if !job.is_cancelled()
                && (only_books || !scoped)
                && let Some((root, ffprobe)) = &books
            {
                let scanned =
                    audiobooks::scan(&db, &events, root, ffprobe, &scope, !only_books, &job).await;
                return result.and(scanned);
            }
            if music_dir.is_none() && books.is_none() {
                return Err("no music folder: set music_dir in the configuration".to_owned());
            }
            result
        })
    })
}

async fn music(
    db: &Db,
    events: &Events,
    root: &Path,
    scope: &Scope,
    job: &Job,
) -> Result<(), String> {
    let estimate = if scope.is_full() {
        last_files(db).await
    } else {
        None
    };
    let started = Instant::now();
    match scan_with(db, events, root, scope, estimate, job).await {
        Ok(report) => {
            let label = if scope.is_full() { "full" } else { "partial" };
            metrics().scan(label, started.elapsed(), &changes(&report));
            Ok(())
        }
        Err(ScanError::Cancelled) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// The scope in the parameters of a job.
fn scope_of(params: &Value) -> Scope {
    match params.get("folders").and_then(Value::as_array) {
        Some(folders) => {
            Scope::partial(folders.iter().filter_map(Value::as_str).map(str::to_owned))
        }
        None => Scope::Full,
    }
}

/// The tracks of each change, for the metrics.
fn changes(report: &Report) -> [(&'static str, u64); 6] {
    let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
    [
        ("added", count(report.added)),
        ("changed", count(report.changed)),
        ("moved", count(report.moved)),
        ("missing", count(report.missing)),
        ("removed", report.removed),
        ("failed", count(report.failed)),
    ]
}

/// The files of the last full scan that ended well: the estimate of the next one.
async fn last_files(db: &Db) -> Option<usize> {
    let files = sqlx::query_scalar!(
        r#"SELECT json_extract(counters, '$.files') AS "files: i64" FROM jobs
           WHERE kind = 'scan' AND state = 'done' AND triggered_by <> 'watcher'
                 AND triggered_by NOT LIKE '%:folder'
           ORDER BY id DESC LIMIT 1"#
    )
    .fetch_optional(db.read())
    .await;
    match files {
        Ok(files) => files.flatten().and_then(|n| usize::try_from(n).ok()),
        Err(e) => {
            tracing::warn!(error = %e, "cannot read the last scan");
            None
        }
    }
}

/// The scan running now and the last one that ended: `GET /api/library/scan`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = ScanState)]
pub struct State {
    pub running: Option<Run>,
    pub last: Option<Run>,
}

/// A scan, as its job row holds it.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = ScanRun)]
pub struct Run {
    pub id: i64,
    /// A scan of some folders: by the file watcher, or of one folder a user asked for.
    pub partial: bool,
    /// `running`, `done`, `failed` or `cancelled`.
    pub state: String,
    pub percent: i64,
    /// `files`, `files_done`, `albums_added`, `tracks_added`, `tracks_changed`, `tracks_removed`.
    pub counters: Value,
    pub error: Option<String>,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

/// The scan running now and the last one that ended.
pub async fn state(db: &Db) -> sqlx::Result<State> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id!",
                  triggered_by = 'watcher' OR triggered_by LIKE '%:folder' AS "partial!: bool",
                  state, progress,
                  counters, error, started_at, finished_at
           FROM jobs WHERE id IN (
               SELECT max(id) FROM jobs WHERE kind = 'scan' AND state = 'running'
               UNION
               SELECT max(id) FROM jobs
               WHERE kind = 'scan' AND state IN ('done', 'failed', 'cancelled'))"#
    )
    .fetch_all(db.read())
    .await?;
    let mut state = State {
        running: None,
        last: None,
    };
    for row in rows {
        let run = Run {
            id: row.id,
            partial: row.partial,
            percent: row.progress,
            counters: serde_json::from_str(&row.counters).unwrap_or_default(),
            error: row.error,
            started_at: row.started_at,
            finished_at: row.finished_at,
            state: row.state,
        };
        if run.state == "running" {
            state.running = Some(run);
        } else {
            state.last = Some(run);
        }
    }
    Ok(state)
}

//! The job `scan`: a scan of the whole music folder, from an admin ("Scansiona ora"),
//! the schedule or the start, or of some folders, from the file watcher. Its progress and counters
//! go to the clients as `job.progress`; cancelling it stops it between batches. See docs/scan.md.

mod retry;
pub use retry::retry_music;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use melodico_core::db::Db;
use melodico_core::events::Events;
use melodico_core::jobs::{Job, JobFn};
use melodico_core::metrics::metrics;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::guard::{Reason, Refusal, Root};
use crate::scan::{Report, ScanError, scan_approved};
use crate::scope::Scope;
use crate::{audiobooks, cleanup};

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
    with_storage(db, events, music_dir, books, None)
}

/// The server supplies its data directory so scheduled scans can retry queued music writes.
pub fn with_storage(
    db: Db,
    events: Events,
    music_dir: Option<PathBuf>,
    books: Option<(PathBuf, PathBuf)>,
    data_dir: Option<&Path>,
) -> JobFn {
    let data_dir = data_dir.map(Arc::<Path>::from);
    let books = books.map(|(root, ffprobe)| (Arc::<Path>::from(root), Arc::<Path>::from(ffprobe)));
    Arc::new(move |job: Job| {
        let (db, events, music_dir, books) =
            (db.clone(), events.clone(), music_dir.clone(), books.clone());
        let data_dir = data_dir.clone();
        Box::pin(async move {
            let only_books = job.params().get("audiobooks").and_then(Value::as_bool) == Some(true);
            let scope = scope_of(job.params());
            let scoped = job.params().get("folders").is_some();
            let mut result = Ok(());
            if !only_books && let Some(music_dir) = music_dir.as_deref() {
                result = music(&db, &events, music_dir, &scope, &job).await;
                // The two roots can be mounted independently. Still scan books if a retry fails.
                if result.is_ok()
                    && let Some(data_dir) = data_dir.as_deref()
                {
                    result = retry::scheduled(&db, music_dir, data_dir, &job)
                        .await
                        .map_err(|e| e.to_string());
                }
            }
            if !job.is_cancelled()
                && (only_books || !scoped)
                && let Some((root, ffprobe)) = &books
            {
                let scanned =
                    audiobooks::scan(&db, &events, root, ffprobe, &scope, !only_books, &job).await;
                if only_books && scope.is_full() && scanned.is_ok() {
                    recovered(&db, &job, "audiobooks").await?;
                }
                if scanned.is_ok()
                    && !job.is_cancelled()
                    && let Some(data) = data_dir.as_deref()
                    && crate::sync::recovery::scheduled(&db, job.id())
                        .await
                        .map_err(|e| e.to_string())?
                {
                    crate::book_sync::retry(&db, root, data, || job.is_cancelled())
                        .await
                        .map_err(|e| e.to_string())?;
                }
                return result.and(scanned);
            }
            if music_dir.is_none() && books.is_none() {
                return Err("no music folder: set music_dir in the configuration".to_owned());
            }
            if scoped && !only_books && music_dir.is_some() && scope.is_full() && result.is_ok() {
                recovered(&db, &job, "music").await?;
            }
            result
        })
    })
}

// Record the scope while job parameters are still available. Only a job
// that actually finishes as done can supersede an earlier refusal.
async fn recovered(db: &Db, job: &Job, root: &str) -> Result<(), String> {
    sqlx::query("UPDATE jobs SET scan_refusals = json_object('checked', ?) WHERE id = ?")
        .bind(root)
        .bind(job.id())
        .execute(db.write())
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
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
    let approved = Root::Music
        .approved(db, job)
        .await?
        .zip(job.params()["missing_days"].as_i64());
    match scan_approved(db, events, root, scope, estimate, job, approved).await {
        Ok(report) => {
            let label = if scope.is_full() { "full" } else { "partial" };
            metrics().scan(label, started.elapsed(), &changes(&report));
            Ok(())
        }
        Err(ScanError::Cancelled) => Ok(()),
        Err(ScanError::Refused(refusal)) => {
            Root::Music.record(db, job, refusal).await?;
            Err("the music folder seems empty or not mounted".to_owned())
        }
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
    /// Admin only. A watcher or folder job does not replace this run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_full: Option<Run>,
    /// Admin only. Latest refusals since the last full scan, newest first (at most two runs).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub partial_refusals: Vec<Run>,
    /// Latest successful single-root recheck, independent of the historical full job.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub music_checked: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audiobooks_checked: Option<i64>,
    /// Admin only. Retention for missing music tracks, in days.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing_days: Option<i64>,
}

/// A scan, as its job row holds it.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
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
    /// Admin only. Counts tracks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub music_refusal: Option<Refusal>,
    /// Admin only. Counts audio files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audiobooks_refusal: Option<Refusal>,
}

impl State {
    /// Prefer a new refusal for this root, without hiding a full scan's warning after
    /// a successful partial scan. An unreadable root gives no reliable loss count.
    pub fn confirmable(&self, root: Root, id: i64) -> Option<Refusal> {
        let checked = match root {
            Root::Music => self.music_checked,
            Root::Audiobooks => self.audiobooks_checked,
        };
        if checked.is_some_and(|job| job >= id) {
            return None;
        }
        self.partial_refusals
            .iter()
            .chain(&self.last_full)
            .find_map(|run| {
                let refusal = match root {
                    Root::Music => run.music_refusal,
                    Root::Audiobooks => run.audiobooks_refusal,
                }?;
                Some((run.id, refusal))
            })
            .filter(|(job, r)| *job == id && r.reason != Reason::Missing && r.missing > 0)
            .map(|(_, r)| r)
    }
}

/// The scan running now and the last one that ended.
pub async fn state(db: &Db) -> sqlx::Result<State> {
    load(db, false).await
}

/// Include the last full job and both guard results for the administrative UI.
pub async fn admin_state(db: &Db) -> sqlx::Result<State> {
    load(db, true).await
}

#[derive(Default, Deserialize)]
struct Refusals {
    music: Option<Refusal>,
    audiobooks: Option<Refusal>,
}

async fn load(db: &Db, admin: bool) -> sqlx::Result<State> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id!",
                  triggered_by = 'watcher' OR triggered_by LIKE '%:folder' AS "partial!: bool",
                  state, progress,
                  counters, error, started_at, finished_at, scan_refusals
           FROM jobs WHERE id IN (
               SELECT max(id) FROM jobs WHERE kind = 'scan' AND state = 'running'
               UNION
               SELECT max(id) FROM jobs
               WHERE kind = 'scan' AND state IN ('done', 'failed', 'cancelled')
               UNION
               SELECT max(id) FROM jobs
               WHERE ?1 AND kind = 'scan' AND state IN ('done', 'failed', 'cancelled')
                     AND triggered_by <> 'watcher' AND triggered_by NOT LIKE '%:folder'
               UNION
               SELECT max(id) FROM jobs
               WHERE ?1 AND kind = 'scan' AND state = 'failed' AND scan_refusals IS NOT NULL
                     AND json_type(scan_refusals, '$.music') = 'object'
               UNION
               SELECT max(id) FROM jobs
               WHERE ?1 AND kind = 'scan' AND state = 'failed' AND scan_refusals IS NOT NULL
                     AND json_type(scan_refusals, '$.audiobooks') = 'object')
           ORDER BY id DESC"#,
        admin
    )
    .fetch_all(db.read())
    .await?;
    let mut state = State {
        running: None,
        last: None,
        last_full: None,
        music_checked: None,
        audiobooks_checked: None,
        partial_refusals: Vec::new(),
        missing_days: if admin {
            let mut reader = db.read().acquire().await?;
            Some(cleanup::missing_days(&mut reader).await?)
        } else {
            None
        },
    };
    for row in rows {
        let refusals: Refusals = row
            .scan_refusals
            .as_deref()
            .filter(|_| admin && row.state == "failed")
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default();
        let run = Run {
            id: row.id,
            partial: row.partial,
            percent: row.progress,
            counters: serde_json::from_str(&row.counters).unwrap_or_default(),
            error: row.error.filter(|_| admin),
            music_refusal: refusals.music,
            audiobooks_refusal: refusals.audiobooks,
            started_at: row.started_at,
            finished_at: row.finished_at,
            state: row.state,
        };
        if run.state == "running" {
            state.running = Some(run);
        } else {
            // Rows arrive newest first. A full scan supersedes every earlier warning.
            if admin && state.last_full.is_none() {
                if !run.partial {
                    state.last_full = Some(run.clone());
                } else if run.music_refusal.is_some() || run.audiobooks_refusal.is_some() {
                    state.partial_refusals.push(run.clone());
                }
            }
            state.last.get_or_insert(run);
        }
    }
    if admin
        && state
            .partial_refusals
            .iter()
            .chain(&state.last_full)
            .any(|run| run.music_refusal.is_some() || run.audiobooks_refusal.is_some())
    {
        (state.music_checked, state.audiobooks_checked) = sqlx::query_as(
            "SELECT max(id) FILTER (WHERE json_extract(scan_refusals, '$.checked') = 'music'),
                    max(id) FILTER (WHERE json_extract(scan_refusals, '$.checked') = 'audiobooks')
             FROM jobs WHERE kind = 'scan' AND state = 'done' AND scan_refusals IS NOT NULL AND id > ?")
            .bind(state.last_full.as_ref().map_or(0, |run| run.id))
            .fetch_one(db.read()).await?;
    }
    Ok(state)
}

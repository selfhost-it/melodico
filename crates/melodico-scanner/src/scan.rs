//! A scan of the music folder: walk, sort the files into sets, tell moves from new
//! files, then write in batches. It can stop between batches: each batch is a
//! transaction, and the end of the scan still runs, so the library stays whole.

use std::collections::HashMap;
use std::fmt;
use std::num::NonZero;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use melodico_core::db::Db;
use melodico_core::events::{Audience, Events};
use rayon::prelude::*;
use rayon::{ThreadPool, ThreadPoolBuilder};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::guard::{self, Refusal};
use crate::plan::{Item, Plan, plan};
use crate::progress::{Observer, Status};
use crate::scope::Scope;
use crate::walk::{self, Tally, Walk};
use crate::write::{Ready, Writer};
use crate::{changes, cleanup, covers, fingerprint, tags};

/// Files read and written in one transaction.
pub const BATCH: usize = 500;
/// How often the progress of the walk is sent.
const WALK_REPORT: Duration = Duration::from_millis(250);

/// What a scan did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub unchanged: usize,
    /// Tracks read again at the same path.
    pub changed: usize,
    pub added: usize,
    /// Tracks found at a new path: by fingerprint, or by tags when the file changed too.
    pub moved: usize,
    /// Tracks whose file went missing in this scan.
    pub missing: usize,
    /// Tracks deleted after their days as missing.
    pub removed: u64,
    /// Files and folders that could not be read: logged, and left as they were.
    pub failed: usize,
}

/// Why a scan stopped.
#[derive(Debug)]
pub enum ScanError {
    /// The music folder looks unmounted: nothing was touched.
    Refused(Refusal),
    Db(sqlx::Error),
    /// A worker thread failed.
    Worker(String),
    /// The scan was asked to stop; what it wrote is whole.
    Cancelled,
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanError::Refused(r) => {
                write!(f, "the music folder seems empty or not mounted ({r})")
            }
            ScanError::Db(e) => write!(f, "database: {e}"),
            ScanError::Worker(e) => write!(f, "worker: {e}"),
            ScanError::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl From<sqlx::Error> for ScanError {
    fn from(e: sqlx::Error) -> Self {
        ScanError::Db(e)
    }
}

/// Scans `music_dir` into the library. A scan that looks like an unmounted folder stops before
/// any write and tells the admins (`events`).
pub async fn scan(db: &Db, events: &Events, music_dir: &Path) -> Result<Report, ScanError> {
    scan_with(db, events, music_dir, &Scope::Full, None, &()).await
}

/// Scans the folders of `scope` in `music_dir`, telling `observer` how it goes; `estimate` is the
/// number of files expected. It stops between batches once `observer` cancels it, with
/// [`ScanError::Cancelled`].
pub async fn scan_with(
    db: &Db,
    events: &Events,
    music_dir: &Path,
    scope: &Scope,
    estimate: Option<usize>,
    observer: &dyn Observer,
) -> Result<Report, ScanError> {
    let root = music_dir.to_path_buf();
    let mut status = Status::new(observer, estimate);
    let walked = walk_reporting(&root, scope, &mut status).await?;
    if observer.cancelled() {
        return Err(ScanError::Cancelled);
    }
    status.files = Some(walked.files.len());
    status.walked = walked.files.len();
    let changes::Snapshot {
        paths,
        was_missing,
        present,
        outside,
    } = changes::snapshot(db, scope).await?;
    let root_readable = !walked.unreadable.iter().any(String::is_empty);
    // A partial scan sees the folder through the tracks outside its scope.
    let files = if walked.empty_root {
        0
    } else {
        walked.files.len() + outside
    };
    let changes = changes::classify(walked.files, paths, &walked.unreadable);
    let mut report = Report {
        unchanged: changes.unchanged,
        changed: changes.changed.len(),
        ..Report::default()
    };
    status.done = changes.unchanged;

    let Plan {
        items,
        moved_to,
        moved,
        gone,
        failed,
    } = plan(db, &root, changes, was_missing).await?;
    report.moved = moved.len();
    report.failed = failed;
    report.missing = gone.len();
    if observer.cancelled() {
        return Err(ScanError::Cancelled);
    }

    let now = unix_now();
    let mut writer = Writer::new(root.clone());
    let mut tx = db.begin_write().await?;
    // The confirmation of an admin is for the scan of the whole folder.
    let confirmed = scope.is_full() && guard::take_confirmation(&mut tx).await?;
    if let Some(refusal) = guard::check(root_readable, files, gone.len(), present) {
        if confirmed {
            tracing::warn!(%refusal, "scan: removal confirmed by an admin");
        } else {
            tx.commit().await?;
            tracing::warn!(%refusal, "scan: the music folder seems empty or not mounted");
            events.publish(guard::EVENT, Audience::Admins, &refusal);
            return Err(ScanError::Refused(refusal));
        }
    }
    cleanup::mark_missing(&mut tx, &gone, now).await?;
    writer.touch_tracks(&mut tx, &gone).await?;
    let mut followed = Vec::new();
    for (album, dir) in majorities(&mut tx, &moved_to).await? {
        if writer.move_album(&mut tx, album, &dir).await? {
            followed.push(album);
        }
    }
    if !followed.is_empty() {
        writer.rehome(&mut tx, &followed, &moved).await?;
    }
    writer.refresh(&mut tx).await?;
    tx.commit().await?;
    status.send(&report, false);

    let written = write_batches(db, &items, &mut writer, &mut report, &mut status).await?;
    let stopped = written < items.len();

    // Also after a stop: nothing is left orphan.
    let mut tx = db.begin_write().await?;
    // Only a full scan looks for every missing track, and any of them may be in what it could not
    // read: a folder, a file or a new file's fingerprint.
    if scope.is_full() && failed == 0 && walked.unreadable.is_empty() {
        let days = cleanup::missing_days(&mut tx).await?;
        let found: Vec<i64> = items.iter().filter_map(|i| i.id).collect();
        report.removed = cleanup::purge(&mut tx, days, now, &found).await?;
    }
    cleanup::drop_empty(&mut tx).await?;
    writer.refresh(&mut tx).await?;
    writer.sweep(&mut tx).await?;
    tx.commit().await?;
    let covered = covers::update(db, &root, scope, &writer.take_refreshed(), observer).await?;
    report.failed += walked.unreadable.len();
    status.albums_added = writer.albums_added;
    if stopped || !covered {
        status.send(&report, false);
        return Err(ScanError::Cancelled);
    }
    status.send(&report, true);
    if scope.is_full() {
        events.publish(guard::MOUNTED, Audience::Admins, &json!({}));
    }
    Ok(report)
}

/// Reads and writes `items` batch by batch, each in one transaction. The number of items done:
/// fewer than all of them if the observer stopped it before the end.
async fn write_batches(
    db: &Db,
    items: &[Item],
    writer: &mut Writer,
    report: &mut Report,
    status: &mut Status<'_>,
) -> Result<usize, ScanError> {
    let mut written = 0;
    for batch in items.chunks(BATCH) {
        if status.observer.cancelled() {
            return Ok(written);
        }
        let ready = read_batch(writer.root(), batch.to_vec()).await?;
        report.failed += batch.len() - ready.len();
        report.added += ready.iter().filter(|r| r.id.is_none()).count();
        let mut tx = db.begin_write().await?;
        for ready in &ready {
            writer.track(&mut tx, ready).await?;
        }
        writer.refresh(&mut tx).await?;
        tx.commit().await?;
        status.albums_added = writer.albums_added;
        status.done += batch.len();
        written += batch.len();
        status.send(report, false);
    }
    Ok(written)
}

/// The walk of `scope`, sending its progress as it goes and stopping it when the observer cancels.
async fn walk_reporting(
    root: &Path,
    scope: &Scope,
    status: &mut Status<'_>,
) -> Result<Walk, ScanError> {
    let tally = Arc::new(Tally::default());
    let walking = blocking({
        let (root, scope, tally) = (root.to_path_buf(), scope.clone(), tally.clone());
        move || walk::walk_scope(&root, &scope, &tally)
    });
    tokio::pin!(walking);
    loop {
        tokio::select! {
            walked = &mut walking => return walked,
            () = tokio::time::sleep(WALK_REPORT) => {
                if status.observer.cancelled() {
                    tally.stop.store(true, Ordering::Relaxed);
                }
                status.walked = tally.found.load(Ordering::Relaxed);
                status.send(&Report::default(), false);
            }
        }
    }
}

/// The albums that follow their tracks: (album, folder) where more than half of the album's
/// tracks moved to that folder.
async fn majorities(
    db: &mut SqliteConnection,
    moved_to: &[(i64, String)],
) -> sqlx::Result<Vec<(i64, String)>> {
    let mut counts: HashMap<i64, HashMap<&str, i64>> = HashMap::new();
    for (album, dir) in moved_to {
        *counts.entry(*album).or_default().entry(dir).or_default() += 1;
    }
    let mut follow = Vec::new();
    for (album, dirs) in counts {
        let Some((dir, count)) = dirs.into_iter().max_by_key(|(dir, n)| (*n, *dir)) else {
            continue;
        };
        let total = sqlx::query_scalar!("SELECT COUNT(*) FROM tracks WHERE album_id = ?", album)
            .fetch_one(&mut *db)
            .await?;
        if count * 2 > total {
            follow.push((album, dir.to_owned()));
        }
    }
    Ok(follow)
}

/// Reads the tags of a batch, and the fingerprints it lacks, on the worker threads.
async fn read_batch(root: &Path, batch: Vec<Item>) -> Result<Vec<Ready>, ScanError> {
    let root = root.to_path_buf();
    blocking(move || {
        batch
            .into_par_iter()
            .filter_map(|item| {
                let path = root.join(&item.file.path);
                let read = tags::read(&path).and_then(|read| {
                    let print = match item.fingerprint {
                        Some(print) => print,
                        None => fingerprint::fingerprint(&path).map_err(|e| e.to_string())?,
                    };
                    Ok((read, print))
                });
                match read {
                    Ok((read, fingerprint)) => Some(Ready {
                        id: item.id,
                        file: item.file,
                        fingerprint,
                        read,
                    }),
                    Err(e) => {
                        tracing::warn!(path = %item.file.path, error = %e, "scan: cannot read");
                        None
                    }
                }
            })
            .collect()
    })
    .await
}

/// Runs `work` off the async threads, on the scan's worker pool.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ScanError> {
    blocking_in(pool(), work).await
}

/// Runs `work` off the async threads, on `pool`.
pub(crate) async fn blocking_in<T: Send + 'static>(
    pool: &'static ThreadPool,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ScanError> {
    tokio::task::spawn_blocking(|| pool.install(work))
        .await
        .map_err(|e| ScanError::Worker(e.to_string()))
}

/// The worker threads of scans: two per core, at most 8, since they mostly wait for the disk (a NAS).
fn pool() -> &'static ThreadPool {
    static POOL: OnceLock<ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(2, NonZero::get);
        ThreadPoolBuilder::new()
            .num_threads((2 * cores).min(8))
            .thread_name(|n| format!("scan-{n}"))
            .build()
            .expect("the scan threads start")
    })
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

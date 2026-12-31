//! Snapshots of the database: `VACUUM INTO {data_dir}/backups/melodico-YYYYMMDD-HHMM.db` (UTC),
//! checked with `PRAGMA integrity_check`; the newest `backup.keep` (default 7) are kept. The job
//! `backup` takes one every night (`schedule.backup`). See docs/backup.md.

pub mod restore;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection};
use tokio_util::sync::CancellationToken;

use crate::db::Db;
use crate::jobs::{Job, JobFn, Progress};

/// The setting with how many snapshots to keep.
pub const KEEP_KEY: &str = "backup.keep";
/// How many snapshots are kept without the setting.
pub const KEEP_DEFAULT: usize = 7;

/// The work of the job `backup`: a snapshot of `db` in `{data_dir}/backups`. The message of the
/// job names the file.
pub fn job(db: Db, data_dir: &Path) -> JobFn {
    let dir = data_dir.join("backups");
    Arc::new(move |job: Job| {
        let (db, dir) = (db.clone(), dir.clone());
        Box::pin(async move {
            let keep = keep(&db).await;
            let file = snapshot(&db, &dir, keep, &job.token()).await?;
            let name = file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            job.report(Progress {
                percent: 100,
                message: name,
                ..Progress::default()
            });
            Ok(())
        })
    })
}

/// Copies `db` to `{dir}/melodico-YYYYMMDD-HHMM.db`, checks the copy and keeps the newest `keep`
/// snapshots. The copy gets its name only once checked, so a failed or cancelled backup leaves no
/// file that looks good; a second backup in the same minute replaces the first.
async fn snapshot(
    db: &Db,
    dir: &Path,
    keep: usize,
    cancel: &CancellationToken,
) -> Result<PathBuf, String> {
    tokio::fs::create_dir_all(dir).await.map_err(on(dir))?;
    let name = format!(
        "melodico-{}.db",
        jiff::Timestamp::now().strftime("%Y%m%d-%H%M")
    );
    let file = dir.join(&name);
    let part = dir.join(format!("{name}.part"));
    remove(&part).await?;
    let target = part.to_str().ok_or("backup path is not valid UTF-8")?;
    let failed = |e: sqlx::Error| snapshot_error(&name, target, &e.to_string());
    // On a read connection: writes go on during the copy. The connection is closed after, so its
    // progress handler goes with it.
    let mut conn = db.read().acquire().await.map_err(failed)?;
    stop_on(&mut conn, cancel).await.map_err(failed)?;
    let copied = sqlx::query("VACUUM INTO ?")
        .bind(target)
        .execute(&mut *conn)
        .await;
    conn.close().await.ok();
    if let Err(e) = copied {
        remove(&part).await.ok();
        return Err(failed(e));
    }
    if let Err(e) = check(&part, cancel).await {
        remove(&part).await.ok();
        return Err(e);
    }
    tokio::fs::rename(&part, &file).await.map_err(on(&file))?;
    crate::metrics::metrics().archived("backup", &file).await;
    rotate(dir, keep).await?;
    Ok(file)
}

// SQLite's ATTACH error can include the output path. Redact only that path in job events.
fn snapshot_error(name: &str, target: &str, cause: &str) -> String {
    let cause = cause.replace(target, &format!("{name}.part"));
    format!("backup {name}: {cause}")
}

/// `PRAGMA integrity_check` of the database file `path`, until `cancel` fires.
async fn check(path: &Path, cancel: &CancellationToken) -> Result<(), String> {
    let failed = |e: sqlx::Error| {
        let corrupt = e
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .and_then(|code| code.parse::<u32>().ok())
            .is_some_and(|code| matches!(code & 255, 11 | 26));
        crate::metrics::metrics().verified(if corrupt { "corrupt" } else { "error" });
        format!("{}: {e}", label(path))
    };
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .immutable(true);
    let mut conn = SqliteConnection::connect_with(&options)
        .await
        .map_err(failed)?;
    stop_on(&mut conn, cancel).await.map_err(failed)?;
    let rows: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_all(&mut conn)
        .await
        .map_err(failed)?;
    // SQLite also considers an empty file a healthy database. Require a known migration
    // history so an empty, unrelated or newer database cannot replace the live one.
    crate::db::check_snapshot(&mut conn).await.map_err(failed)?;
    conn.close().await.map_err(failed)?;
    crate::metrics::metrics().verified(if rows == ["ok"] { "ok" } else { "corrupt" });
    if rows == ["ok"] {
        Ok(())
    } else {
        Err(format!(
            "{}: integrity_check: {}",
            label(path),
            rows.join("; ")
        ))
    }
}

/// Makes SQLite interrupt the statements of `conn` once `cancel` fires: a long copy or check stops
/// at once instead of holding a connection until it ends.
async fn stop_on(
    conn: &mut SqliteConnection,
    cancel: &CancellationToken,
) -> Result<(), sqlx::Error> {
    let cancel = cancel.clone();
    conn.lock_handle()
        .await?
        .set_progress_handler(1000, move || !cancel.is_cancelled());
    Ok(())
}

/// Deletes the snapshots in `dir` but the newest `keep`, and the copies a crash left unfinished.
/// The snapshots taken before a migration (`pre-migration-*`) follow their own rule.
async fn rotate(dir: &Path, keep: usize) -> Result<(), String> {
    let mut snapshots = Vec::new();
    let mut entries = tokio::fs::read_dir(dir).await.map_err(on(dir))?;
    while let Some(entry) = entries.next_entry().await.map_err(on(dir))? {
        let path = entry.path();
        match entry.file_name().to_str() {
            Some(name) if is_snapshot(name) => snapshots.push(path),
            Some(name) if name.strip_suffix(".part").is_some_and(is_snapshot) => {
                remove(&path).await?;
            }
            _ => {}
        }
    }
    // The UTC time in the name sorts them from the oldest.
    snapshots.sort();
    let old = snapshots.len().saturating_sub(keep.max(1));
    for path in &snapshots[..old] {
        remove(path).await?;
    }
    Ok(())
}

/// A finished backup on disk.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct Snapshot {
    pub file: String,
    /// UTC start time in the file name, in seconds since 1970.
    pub at: i64,
}

/// Finished snapshots in the backup directory, oldest first. Run on a blocking thread.
pub fn snapshots(dir: &Path) -> io::Result<Vec<Snapshot>> {
    let entries = match std::fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        result => result?,
    };
    let mut list = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Ok(file) = entry.file_name().into_string() else {
            continue;
        };
        if !entry.file_type()?.is_file() || !restore::available(dir, &file) {
            continue;
        }
        if let Ok(date) = jiff::civil::DateTime::strptime("melodico-%Y%m%d-%H%M.db", &file)
            && let Ok(timestamp) = jiff::tz::Offset::UTC.to_timestamp(date)
        {
            list.push(Snapshot {
                file,
                at: timestamp.as_second(),
            });
        }
    }
    list.sort_unstable_by_key(|s| s.at);
    Ok(list)
}

/// True for `melodico-YYYYMMDD-HHMM.db`.
fn is_snapshot(name: &str) -> bool {
    name.strip_prefix("melodico-")
        .and_then(|name| name.strip_suffix(".db"))
        .is_some_and(|stamp| {
            stamp.len() == 13
                && stamp.bytes().enumerate().all(|(i, byte)| {
                    if i == 8 {
                        byte == b'-'
                    } else {
                        byte.is_ascii_digit()
                    }
                })
        })
}

/// The setting `backup.keep`: a whole number from 1, else the default with a warning.
pub async fn keep(db: &Db) -> usize {
    let value = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", KEEP_KEY)
        .fetch_optional(db.read())
        .await;
    match value {
        Ok(None) => KEEP_DEFAULT,
        Ok(Some(value)) => value
            .parse::<usize>()
            .ok()
            .filter(|&keep| keep >= 1)
            .unwrap_or_else(|| {
                tracing::warn!(
                    key = KEEP_KEY,
                    value,
                    "invalid setting: the default applies"
                );
                KEEP_DEFAULT
            }),
        Err(e) => {
            tracing::error!(key = KEEP_KEY, error = %e, "cannot read the setting");
            KEEP_DEFAULT
        }
    }
}

/// Deletes `path` if it exists.
async fn remove(path: &Path) -> Result<(), String> {
    match tokio::fs::remove_file(path).await {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(on(path)(e)),
        _ => Ok(()),
    }
}

/// Job messages reach every signed-in user. Only include the last path component.
fn label(path: &Path) -> &str {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("backup")
}

/// The message of an I/O error on `path`.
fn on(path: &Path) -> impl FnOnce(io::Error) -> String + '_ {
    move |e| format!("{}: {e}", label(path))
}

/// Lightweight inventory of published files. Only creation and restore perform
/// the expensive integrity check. Reject a missing database header or truncated pages.
pub(crate) fn inventory(dir: &Path) -> io::Result<(i64, i64, i64)> {
    use std::io::Read;
    let mut latest = (0, 0, 0);
    for snapshot in snapshots(dir)? {
        let Ok(mut file) = restore::source(dir, &snapshot.file) else {
            continue;
        };
        let mut header = [0u8; 100];
        if file.read_exact(&mut header).is_err() || !header.starts_with(b"SQLite format 3\0") {
            continue;
        }
        let page = match u16::from_be_bytes([header[16], header[17]]) {
            1 => 65536,
            n if n.is_power_of_two() && n >= 512 => u64::from(n),
            _ => continue,
        };
        let pages = u32::from_be_bytes([header[28], header[29], header[30], header[31]]);
        let size = file.metadata()?.len();
        if pages > 0 && size == page * u64::from(pages) {
            latest = (
                latest.0 + 1,
                snapshot.at,
                i64::try_from(size).unwrap_or(i64::MAX),
            );
        }
    }
    Ok(latest)
}

#[cfg(test)]
mod tests;

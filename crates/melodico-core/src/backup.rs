//! Snapshots of the database: `VACUUM INTO {data_dir}/backups/melodico-YYYYMMDD-HHMM.db` (UTC),
//! checked with `PRAGMA integrity_check`; the newest `backup.keep` (default 7) are kept. The job
//! `backup` takes one every night (`schedule.backup`). See docs/backup.md.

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
    let target = part
        .to_str()
        .ok_or_else(|| format!("{}: not valid UTF-8", dir.display()))?;
    let failed = |e: sqlx::Error| format!("backup {}: {e}", file.display());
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
    rotate(dir, keep).await?;
    Ok(file)
}

/// `PRAGMA integrity_check` of the database file `path`, until `cancel` fires.
async fn check(path: &Path, cancel: &CancellationToken) -> Result<(), String> {
    let failed = |e: sqlx::Error| format!("{}: {e}", path.display());
    let options = SqliteConnectOptions::new().filename(path);
    let mut conn = SqliteConnection::connect_with(&options)
        .await
        .map_err(failed)?;
    stop_on(&mut conn, cancel).await.map_err(failed)?;
    let rows: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_all(&mut conn)
        .await
        .map_err(failed)?;
    conn.close().await.map_err(failed)?;
    if rows == ["ok"] {
        Ok(())
    } else {
        Err(format!(
            "{}: integrity_check: {}",
            path.display(),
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

/// The message of an I/O error on `path`.
fn on(path: &Path) -> impl FnOnce(io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

#[cfg(test)]
mod tests;

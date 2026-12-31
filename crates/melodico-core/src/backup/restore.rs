//! Prepare a server snapshot while the database is online. Replace it only at the next start.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use rustix::fs::{Mode, OFlags, open, openat};
use tokio_util::sync::CancellationToken;

use super::{check, is_snapshot, keep, remove, snapshot};
use crate::db::{Db, FILE};

/// The only names accepted by the restore endpoint and by the startup scan.
pub fn valid_name(name: &str) -> bool {
    is_snapshot(name) && jiff::civil::DateTime::strptime("melodico-%Y%m%d-%H%M.db", name).is_ok()
}

/// The backup directory may point at another disk. Open a regular file within it without
/// following a file symlink. A hard-linked snapshot is safe to read into a private copy.
pub(super) fn source(dir: &Path, name: &str) -> io::Result<File> {
    if !valid_name(name) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let flags = OFlags::RDONLY | OFlags::CLOEXEC;
    let dir = open(dir, flags | OFlags::DIRECTORY, Mode::empty())?;
    let file = File::from(openat(
        dir,
        name,
        flags | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )?);
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

/// Whether the request names an available server snapshot.
pub fn available(dir: &Path, name: &str) -> bool {
    source(dir, name).is_ok()
}

/// Copy before rotation, even when only one backup is kept. Check the exact bytes that will
/// replace the database. A crash before the safety backup finishes must leave only a partial file.
pub async fn prepare(
    db: &Db,
    data: &Path,
    name: &str,
    cancel: &CancellationToken,
) -> Result<(), String> {
    let backups = data.join("backups");
    let source = source(&backups, name).map_err(|e| {
        crate::metrics::metrics().verified(if e.kind() == io::ErrorKind::NotFound {
            "missing"
        } else {
            "error"
        });
        format!("cannot open the backup: {e}")
    })?;
    let pending = data.join(format!("restore-{name}"));
    let part = data.join(format!("restore-{name}.part"));
    remove(&part)
        .await
        .map_err(|e| format!("cannot clear partial restore: {e}"))?;
    let result = async {
        copy(source, &part, cancel)
            .await
            .map_err(|e| format!("cannot copy the backup: {e}"))?;
        check(&part, cancel)
            .await
            .map_err(|e| format!("cannot validate the backup: {e}"))?;
        snapshot(db, &backups, keep(db).await, cancel)
            .await
            .map_err(|e| format!("cannot back up the current database: {e}"))?;
        if cancel.is_cancelled() {
            return Err("restore cancelled".to_owned());
        }
        fs::rename(&part, pending).map_err(|e| format!("cannot stage the restore: {e}"))
    }
    .await;
    if result.is_err()
        && let Err(error) = remove(&part).await
    {
        tracing::warn!(%error, "cannot clear partial restore");
    }
    result
}

async fn copy(source: File, part: &Path, cancel: &CancellationToken) -> io::Result<()> {
    let mut input = tokio::fs::File::from_std(source);
    let mut output = tokio::fs::File::create_new(part).await?;
    tokio::select! {
        () = cancel.cancelled() => return Err(io::ErrorKind::Interrupted.into()),
        copied = tokio::io::copy(&mut input, &mut output) => { copied?; }
    }
    output.sync_all().await
}

/// Before opening SQLite, consume the newest pending restore once. A failed replacement is
/// quarantined so that a later ordinary restart cannot unexpectedly apply it.
pub fn apply_pending(data: &Path) -> Option<String> {
    match apply(data) {
        Ok(name) => name,
        Err(error) => {
            tracing::error!(%error, "cannot apply pending restore, keeping the previous database");
            None
        }
    }
}

fn apply(data: &Path) -> io::Result<Option<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(data)? {
        let entry = entry?;
        let Ok(file) = entry.file_name().into_string() else {
            continue;
        };
        let Some(name) = file.strip_prefix("restore-") else {
            continue;
        };
        if !entry.file_type()?.is_file() {
            continue;
        }
        if name.strip_suffix(".part").is_some_and(valid_name) {
            fs::remove_file(entry.path())?;
        } else if valid_name(name) && entry.metadata()?.nlink() == 1 {
            names.push(name.to_owned());
        }
    }
    names.sort_unstable();
    let Some(name) = names.pop() else {
        return Ok(None);
    };
    for old in names {
        fs::remove_file(data.join(format!("restore-{old}")))?;
    }
    let pending = data.join(format!("restore-{name}"));
    let installed = replace(data, &pending);
    crate::metrics::metrics().applied(installed.is_ok());
    if let Err(error) = installed {
        fs::rename(&pending, data.join(format!("restore-{name}.failed")))?;
        return Err(error);
    }
    tracing::info!(file = name, "restored database");
    Ok(Some(name))
}

fn replace(data: &Path, pending: &Path) -> io::Result<()> {
    // Shared memory is disposable. Preserve any uncheckpointed WAL if replacement fails.
    let shm = data.join("melodico.db-shm");
    let wal = data.join("melodico.db-wal");
    let saved = data.join("melodico.db-wal.previous");
    if shm.try_exists()? {
        fs::remove_file(shm)?;
    }
    let had_wal = wal.try_exists()?;
    if had_wal {
        fs::rename(&wal, &saved)?;
    }
    if let Err(error) = fs::rename(pending, data.join(FILE)) {
        if had_wal {
            fs::rename(saved, wal)?;
        }
        return Err(error);
    }
    if had_wal && let Err(error) = fs::remove_file(saved) {
        tracing::warn!(%error, "cannot remove old database journal");
    }
    Ok(())
}

#[cfg(test)]
mod tests;

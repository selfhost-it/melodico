//! An explicit write check on a library root or the destinations of failed saves.

use std::collections::BTreeMap;
use std::os::fd::OwnedFd;
use std::path::{Component, Path, PathBuf};

use rustix::fs::{
    AtFlags, Mode, OFlags, fdatasync, fstat, mkdirat, open, openat, statat, unlinkat,
};
use rustix::io::{Errno, write};

use super::{Reason, WriteFailures};

/// A new selection checks only the configured root. A recheck also revisits
/// known failures for the selected library. The caller supplies no new paths.
pub enum Request<'a> {
    Select,
    Recheck(&'a WriteFailures),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = MediaProbeStage)]
pub enum Stage {
    OpenFolder,
    Create,
    Write,
    Remove,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, utoipa::ToSchema)]
#[schema(as = MediaProbeFailure)]
pub struct Failure {
    pub stage: Stage,
    pub reason: Reason,
}

impl Failure {
    fn at(stage: Stage) -> impl FnOnce(Errno) -> Self {
        move |error| Self {
            stage,
            reason: match (stage, error) {
                (Stage::Create, Errno::NOTSUP) => Reason::ProbeUnsupported,
                _ => error.into(),
            },
        }
    }
}

#[derive(Debug)]
pub struct Report {
    pub root: Result<(), Failure>,
    /// Unix seconds at completion of the root probe.
    pub checked_at: i64,
    /// Relative folders actually checked, each once.
    pub folders: BTreeMap<PathBuf, Result<(), Failure>>,
}

impl Report {
    /// An absent entry means that this folder was not tested.
    pub fn outcome(&self, relative: &Path) -> Option<Result<(), Failure>> {
        if relative.as_os_str().is_empty() {
            Some(self.root)
        } else {
            self.folders.get(relative).copied()
        }
    }
}

const DIR: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC);

/// Synchronous filesystem work. Call only for an explicitly selected library
/// and run off the async executor. Never create missing library folders or scan the tree.
pub fn check(configured: &Path, request: Request<'_>) -> Report {
    // An operator may use a symlink for the configured root. Resolve it once.
    let directory = open(configured, DIR, Mode::empty());
    let root = match &directory {
        Ok(folder) => probe(folder),
        Err(error) => Err(Failure::at(Stage::OpenFolder)(*error)),
    };
    let mut report = Report {
        root,
        checked_at: jiff::Timestamp::now().as_second(),
        folders: BTreeMap::new(),
    };
    if let (Ok(directory), Request::Recheck(known)) = (directory, request) {
        for (_, path, _) in known.folders() {
            // The root may itself contain a work. Never test it twice.
            if report.outcome(path).is_none() {
                let outcome = child(&directory, path)
                    .map_err(Failure::at(Stage::OpenFolder))
                    .and_then(|folder| probe(&folder));
                report.folders.insert(path.to_owned(), outcome);
            }
        }
    }
    report
}

fn child(root: &OwnedFd, path: &Path) -> rustix::io::Result<OwnedFd> {
    let mut folder = None;
    for part in path.components() {
        let Component::Normal(name) = part else {
            return Err(Errno::INVAL);
        };
        folder = Some(openat(
            folder.as_ref().unwrap_or(root),
            name,
            DIR | OFlags::NOFOLLOW,
            Mode::empty(),
        )?);
    }
    folder.ok_or(Errno::INVAL)
}

fn probe(folder: &OwnedFd) -> Result<(), Failure> {
    // An exclusive anonymous inode has no directory entry to replace. The
    // kernel removes it when we drop the descriptor, even on a write error.
    let flags = OFlags::TMPFILE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC;
    match openat(folder, ".", flags, Mode::from_raw_mode(0o600)) {
        Ok(file) => write_probe(&file).map_err(Failure::at(Stage::Write)),
        Err(Errno::NOTSUP | Errno::INVAL | Errno::ISDIR | Errno::NOENT) => {
            let mut random = [0; 16];
            getrandom::fill(&mut random).map_err(|_| Failure::at(Stage::Create)(Errno::IO))?;
            let name = format!(".melodico-access-{}.tmp", hex::encode(random));
            private_probe(folder, &name, write_probe)
        }
        Err(error) => Err(Failure::at(Stage::Create)(error)),
    }
}

fn write_probe(file: &OwnedFd) -> rustix::io::Result<()> {
    let bytes = b"ok";
    if write(file, bytes)? != bytes.len() {
        return Err(Errno::IO);
    }
    fdatasync(file)
}

// Filesystems without anonymous temporary files need a scratch directory.
// Never unlink a file by name in a shared library. Only trust a private,
// pinned folder. Refuse the fallback if others can also replace that folder.
fn private_probe(
    folder: &OwnedFd,
    name: &str,
    write_bytes: impl FnOnce(&OwnedFd) -> rustix::io::Result<()>,
) -> Result<(), Failure> {
    let owner = rustix::process::geteuid().as_raw();
    let parent = fstat(folder).map_err(Failure::at(Stage::OpenFolder))?;
    if (parent.st_uid != owner && parent.st_uid != 0)
        || (parent.st_mode & 0o022 != 0 && parent.st_mode & 0o1000 == 0)
    {
        return Err(Failure::at(Stage::Create)(Errno::NOTSUP));
    }
    mkdirat(folder, name, Mode::from_raw_mode(0o700)).map_err(Failure::at(Stage::Create))?;
    let scratch = openat(folder, name, DIR | OFlags::NOFOLLOW, Mode::empty());
    let result = match &scratch {
        Ok(fd) => match fstat(fd) {
            Ok(stat)
                if stat.st_uid == owner
                    && !Mode::from_raw_mode(stat.st_mode).intersects(Mode::RWXG | Mode::RWXO) =>
            {
                try_file(fd, "probe", write_bytes)
            }
            Ok(_) => Err(Failure::at(Stage::Create)(Errno::NOTSUP)),
            Err(error) => Err(Failure::at(Stage::OpenFolder)(error)),
        },
        Err(error) => Err(Failure::at(Stage::OpenFolder)(*error)),
    };
    // Only remove an empty directory. Never recurse or remove a replacement file.
    if let Ok(fd) = scratch {
        same_entry(folder, name, &fd).map_err(Failure::at(Stage::Remove))?;
    }
    unlinkat(folder, name, AtFlags::REMOVEDIR).map_err(Failure::at(Stage::Remove))?;
    result
}

fn try_file(
    folder: &OwnedFd,
    name: &str,
    write_bytes: impl FnOnce(&OwnedFd) -> rustix::io::Result<()>,
) -> Result<(), Failure> {
    let flags = OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let file = openat(folder, name, flags, Mode::from_raw_mode(0o600))
        .map_err(Failure::at(Stage::Create))?;
    let result = write_bytes(&file);
    // Always try to remove our file, even on a write error. Preserve a replacement.
    same_entry(folder, name, &file).map_err(Failure::at(Stage::Remove))?;
    unlinkat(folder, name, AtFlags::empty()).map_err(Failure::at(Stage::Remove))?;
    result.map_err(Failure::at(Stage::Write))
}

fn same_entry(folder: &OwnedFd, name: &str, file: &OwnedFd) -> rustix::io::Result<()> {
    let ours = fstat(file)?;
    let entry = statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)?;
    if (ours.st_dev, ours.st_ino) != (entry.st_dev, entry.st_ino) {
        return Err(Errno::STALE);
    }
    Ok(())
}

#[cfg(test)]
mod tests;

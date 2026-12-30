//! Effective access to a configured media root and failures in specific folders.
//! The preliminary check never creates a file or walks the tree.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use rustix::fs::{Access, AtFlags, Mode, OFlags, StatVfsMountFlags, accessat, fstatvfs, open};
use rustix::io::Errno;

use super::Config;

pub mod probe;

/// Only these two configured roots can be checked.
#[derive(
    Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MediaRoot {
    Music,
    Audiobooks,
}

impl MediaRoot {
    pub fn path(self, config: &Config) -> Option<&Path> {
        match self {
            Self::Music => config.music_dir.as_deref(),
            Self::Audiobooks => config.audiobooks_dir.as_deref(),
        }
    }

    /// Check just this root with the effective credentials of the server.
    pub fn preliminary(self, config: &Config) -> Preliminary {
        self.preliminary_at(self.path(config))
    }

    /// Check a server's copy of this configured root.
    pub fn preliminary_at(self, path: Option<&Path>) -> Preliminary {
        let result = match path {
            None => (RootAccess::Unconfigured, None),
            Some(path) => inspect(path),
        };
        Preliminary {
            root: self,
            access: result.0,
            reason: result.1,
            checked_at: jiff::Timestamp::now().as_second(),
        }
    }
}

/// A snapshot of permissions on the root itself. Its timestamp is independent
/// of the last explicit write test, which a refresh must leave untouched.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, utoipa::ToSchema)]
#[schema(as = MediaPreliminary)]
pub struct Preliminary {
    pub root: MediaRoot,
    pub access: RootAccess,
    #[schema(required = true)]
    pub reason: Option<Reason>,
    /// Unix seconds at completion.
    pub checked_at: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = MediaRootAccess)]
pub enum RootAccess {
    Unconfigured,
    Unreachable,
    Unreadable,
    ReadOnly,
    /// The OS allows writing to the root. No actual write has been attempted.
    AppearsWritable,
    Inconclusive,
}

/// Path-free reasons for access problems.
#[derive(
    Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[schema(as = MediaReason)]
pub enum Reason {
    Missing,
    NotDirectory,
    PermissionDenied,
    ReadOnlyMount,
    OutOfSpace,
    TimedOut,
    /// The volume or directory cannot safely host the temporary probe.
    ProbeUnsupported,
    Io,
}

impl From<Errno> for Reason {
    fn from(error: Errno) -> Self {
        match error {
            Errno::NOENT | Errno::STALE => Self::Missing,
            Errno::NOTDIR => Self::NotDirectory,
            Errno::ACCESS | Errno::PERM => Self::PermissionDenied,
            Errno::ROFS => Self::ReadOnlyMount,
            Errno::TIMEDOUT => Self::TimedOut,
            Errno::NOSPC | Errno::DQUOT => Self::OutOfSpace,
            _ => Self::Io,
        }
    }
}

fn inspect(path: &Path) -> (RootAccess, Option<Reason>) {
    // The operator may have configured a symlink as the root. Pin that
    // directory for all checks, without following any paths below it.
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let folder = match open(path, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(error) => return failure(error, false),
    };
    // A readable directory without search permission cannot be used to open tracks.
    if let Err(error) = accessat(&folder, ".", Access::EXEC_OK, AtFlags::EACCESS) {
        return failure(error, false);
    }
    // A read-only mount may also report EACCES for a non-owner.
    if fstatvfs(&folder).is_ok_and(|s| s.f_flag.contains(StatVfsMountFlags::RDONLY)) {
        return failure(Errno::ROFS, true);
    }
    match accessat(&folder, ".", Access::WRITE_OK, AtFlags::EACCESS) {
        Ok(()) => (RootAccess::AppearsWritable, None),
        Err(error) => failure(error, true),
    }
}

fn failure(error: Errno, readable: bool) -> (RootAccess, Option<Reason>) {
    let reason = Reason::from(error);
    let access = match reason {
        Reason::Missing | Reason::NotDirectory => RootAccess::Unreachable,
        Reason::PermissionDenied if !readable => RootAccess::Unreadable,
        Reason::PermissionDenied | Reason::ReadOnlyMount => RootAccess::ReadOnly,
        Reason::OutOfSpace | Reason::TimedOut | Reason::ProbeUnsupported | Reason::Io => {
            RootAccess::Inconclusive
        }
    };
    (access, Some(reason))
}

/// Failed writes for one library. Each album or book counts once, even
/// when writes failed in more than one of its disc or chapter folders.
#[derive(Clone, Debug, Default)]
pub struct WriteFailures {
    by_work: BTreeMap<i64, BTreeMap<PathBuf, Problem>>,
}

#[derive(Clone, Copy, Debug)]
struct Problem {
    reason: Reason,
    stage: Option<probe::Stage>,
}

impl WriteFailures {
    /// Record the latest failure in a folder relative to the configured root.
    /// The empty path denotes a work stored directly in the root.
    pub fn record(&mut self, work: i64, folder: &Path, reason: Reason) -> std::io::Result<()> {
        if folder
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        self.by_work.entry(work).or_default().insert(
            folder.to_owned(),
            Problem {
                reason,
                stage: None,
            },
        );
        Ok(())
    }

    /// Clear a specific problem after recovery. A root check alone never
    /// clears a failed write or says anything about unvisited folders.
    pub fn clear(&mut self, work: i64, folder: &Path) {
        if let Some(folders) = self.by_work.get_mut(&work) {
            folders.remove(folder);
            if folders.is_empty() {
                self.by_work.remove(&work);
            }
        }
    }

    /// Keep a failed probe's stage until that destination recovers or a new save replaces it.
    pub fn stage(&self, work: i64, folder: &Path) -> Option<probe::Stage> {
        self.by_work.get(&work)?.get(folder)?.stage
    }

    pub fn apply(&mut self, report: &probe::Report) {
        self.by_work.retain(|_, folders| {
            folders.retain(|path, problem| match report.outcome(path) {
                Some(Ok(())) => false,
                Some(Err(error)) => {
                    problem.reason = error.reason;
                    problem.stage = Some(error.stage);
                    true
                }
                None => true,
            });
            !folders.is_empty()
        });
    }

    pub fn affected_works(&self) -> usize {
        self.by_work.len()
    }

    pub fn folders(&self) -> impl Iterator<Item = (i64, &Path, Reason)> {
        self.by_work.iter().flat_map(|(&work, folders)| {
            folders
                .iter()
                .map(move |(path, problem)| (work, path.as_path(), problem.reason))
        })
    }
}

#[cfg(test)]
mod tests;

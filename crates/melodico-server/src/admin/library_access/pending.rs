//! Per-library access history. A successful probe clears a permission issue,
//! never a pending save. The save must still check its destination and version.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use melodico_core::config::media::{MediaRoot, Reason, WriteFailures};
use tokio::sync::Mutex as AsyncMutex;

use super::{Action, MediaProbe};

/// Each library serializes its own checks. No global lock across network volumes.
#[derive(Default)]
pub struct AccessChecks {
    music: Checks,
    audiobooks: Checks,
}

#[derive(Default)]
pub(super) struct Checks {
    pub(super) gate: Arc<AsyncMutex<()>>,
    history: Mutex<History>,
}

impl Checks {
    pub(super) fn history(&self) -> MutexGuard<'_, History> {
        self.history.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Default)]
pub(super) struct History {
    pub(super) last_probe: Option<MediaProbe>,
    pub(super) failures: WriteFailures,
    stored: BTreeSet<(i64, PathBuf)>,
    verified: Vec<(i64, PathBuf)>,
}

impl AccessChecks {
    pub(super) fn for_root(&self, root: MediaRoot) -> &Checks {
        match root {
            MediaRoot::Music => &self.music,
            MediaRoot::Audiobooks => &self.audiobooks,
        }
    }

    pub(crate) fn take_verified(&self, root: MediaRoot) -> Vec<(i64, PathBuf)> {
        std::mem::take(&mut self.for_root(root).history().verified)
    }

    /// Refresh durable failures after restarts, scheduled retries and storage changes.
    pub(crate) async fn persisted(
        &self,
        root: MediaRoot,
        issues: Vec<(i64, PathBuf, Reason)>,
    ) -> std::io::Result<()> {
        let checks = self.for_root(root);
        let _permit = checks.gate.lock().await;
        let mut history = checks.history();
        let mut current = BTreeSet::new();
        for (id, path, reason) in issues {
            if history.failures.stage(id, &path).is_none() {
                history.failures.record(id, &path, reason)?;
            }
            current.insert((id, path));
        }
        let previous = std::mem::replace(&mut history.stored, current);
        for (id, path) in previous {
            if !history.stored.contains(&(id, path.clone())) {
                history.failures.clear(id, &path);
            }
        }
        Ok(())
    }

    /// The result of a real save in a known, library-relative folder.
    pub async fn saved(
        &self,
        root: MediaRoot,
        work: i64,
        folder: &Path,
        outcome: Result<(), Reason>,
    ) -> std::io::Result<()> {
        let checks = self.for_root(root);
        let _permit = checks.gate.lock().await;
        let mut history = checks.history();
        match outcome {
            Ok(()) => history.failures.clear(work, folder),
            Err(reason) => history.failures.record(work, folder, reason)?,
        }
        Ok(())
    }
}

impl History {
    pub(super) fn apply(&mut self, probe: &melodico_core::config::media::probe::Report) {
        self.verified = self
            .stored
            .iter()
            .filter(|(_, path)| matches!(probe.outcome(path), Some(Ok(()))))
            .cloned()
            .collect();
        self.failures.apply(probe);
    }

    pub(super) fn targets(&self, action: Option<Action>) -> WriteFailures {
        if matches!(action, Some(Action::Recheck)) {
            self.failures.clone()
        } else {
            WriteFailures::default()
        }
    }
}

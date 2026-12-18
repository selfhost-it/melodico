//! The file watcher: a change in the music folder starts a partial scan of the album
//! folders it touched, once the folder has been quiet for [`DEBOUNCE`].

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use melodico_core::db::Db;
use melodico_core::jobs::{Jobs, StartError, Trigger};
use notify::{ErrorKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};
use serde::Serialize;
use serde_json::json;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::{Instant, sleep_until};

use crate::KIND;
use crate::folders::album_dir;
use crate::walk::{SKIPPED_DIRS, is_audio, is_audiobook_audio};
use crate::write::dir_of;

/// The setting that turns the watcher off with `false`; read at start.
pub const SETTING: &str = "scan.watch";
/// How long after the last change the scan starts.
pub const DEBOUNCE: Duration = Duration::from_secs(2);

/// What the file watcher does now: the settings page shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = WatcherState)]
pub enum State {
    #[default]
    /// Adding the watches of the folders, long for a large library.
    Starting,
    /// Watching the music folder.
    Running,
    /// Off by the setting [`SETTING`].
    Off,
    /// Off because it could not watch, or went past the limit of the system: the log says why.
    Failed,
}

/// The [`State`] of the watcher, shared with those who show it.
#[derive(Clone, Debug, Default)]
pub struct Status(Arc<Mutex<State>>);

impl Status {
    /// The state now.
    pub fn get(&self) -> State {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, state: State) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = state;
    }
}

/// Watches `root` until `stop`, unless the setting [`SETTING`] is `false`; `status` tells how it goes.
pub async fn run(
    db: Db,
    jobs: Jobs,
    root: PathBuf,
    status: Status,
    stop: impl Future<Output = ()>,
) {
    if !enabled(&db).await {
        status.set(State::Off);
        tracing::info!("file watcher off (setting {SETTING})");
        return;
    }
    run_root(root, jobs, status, stop, false).await;
}

/// Adds the audiobook root to the same debounced scan queue when the watcher is enabled.
pub async fn run_audiobooks(db: Db, jobs: Jobs, root: PathBuf, stop: impl Future<Output = ()>) {
    if enabled(&db).await {
        run_root(root, jobs, Status::default(), stop, true).await;
    }
}

async fn run_root(
    root: PathBuf,
    jobs: Jobs,
    status: Status,
    stop: impl Future<Output = ()>,
    audiobooks: bool,
) {
    match Watcher::start(root, jobs).await {
        Ok(mut watcher) => {
            watcher.audiobooks = audiobooks;
            status.set(State::Running);
            tracing::info!(path = %watcher.root.display(), "watching library folder");
            if let Some(e) = watcher.run(stop).await {
                status.set(State::Failed);
                off(&e);
            }
        }
        Err(e) => {
            status.set(State::Failed);
            off(&e);
        }
    }
}

/// The setting [`SETTING`]: on unless it is `false`.
pub async fn enabled(db: &Db) -> bool {
    let value = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", SETTING)
        .fetch_optional(db.read())
        .await;
    match value {
        Ok(value) => value.is_none_or(|value| value.trim() != "false"),
        Err(e) => {
            tracing::error!(error = %e, "cannot read {SETTING}: the watcher stays on");
            true
        }
    }
}

/// A recursive watch of the music folder (inotify on Linux).
pub struct Watcher {
    root: PathBuf,
    jobs: Jobs,
    events: UnboundedReceiver<notify::Result<Event>>,
    _handle: RecommendedWatcher,
    audiobooks: bool,
}

impl Watcher {
    /// Watches every folder under `root`.
    pub async fn start(root: PathBuf, jobs: Jobs) -> notify::Result<Self> {
        let (sender, events) = unbounded_channel();
        let dir = root.clone();
        // One watch per folder: long for a large library.
        let started = tokio::task::spawn_blocking(move || {
            let mut watcher = notify::recommended_watcher(move |event| {
                let _ = sender.send(event);
            })?;
            watcher.watch(&dir, RecursiveMode::Recursive)?;
            Ok::<_, notify::Error>(watcher)
        })
        .await
        .map_err(|e| notify::Error::generic(&e.to_string()))??;
        Ok(Self {
            root,
            jobs,
            events,
            _handle: started,
            audiobooks: false,
        })
    }

    /// Gathers the album folders that change and scans them [`DEBOUNCE`] after the last change,
    /// until `stop`; the error that stopped it before, past the limit of the system.
    pub async fn run(mut self, stop: impl Future<Output = ()>) -> Option<notify::Error> {
        tokio::pin!(stop);
        let mut pending = BTreeSet::new();
        let mut due = None;
        loop {
            tokio::select! {
                () = &mut stop => return None,
                event = self.events.recv() => match event {
                    None => return None,
                    Some(Ok(event)) if matches!(event.kind, EventKind::Access(_)) => {}
                    Some(Ok(event)) => {
                        let before = pending.len();
                        pending.extend(event.paths.iter().filter_map(|p| {
                            if self.audiobooks { audiobook_folder_of(&self.root, p) }
                            else { folder_of(&self.root, p) }
                        }));
                        if pending.len() > before || due.is_some() {
                            due = Some(Instant::now() + DEBOUNCE);
                        }
                    }
                    Some(Err(e)) if matches!(e.kind, ErrorKind::MaxFilesWatch) => return Some(e),
                    Some(Err(e)) => tracing::warn!(error = %e, "file watcher"),
                },
                () = sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => {
                    due = self.scan(&mut pending).await.then(|| Instant::now() + DEBOUNCE);
                }
            }
        }
    }

    /// Starts the scan of `pending`. True if a scan is running: it is tried again later.
    async fn scan(&self, pending: &mut BTreeSet<String>) -> bool {
        let folders = if self.audiobooks {
            json!({ "audiobooks": true, "folders": pending })
        } else {
            json!({ "folders": pending })
        };
        match self.jobs.start_with(KIND, Trigger::Watcher, folders).await {
            Ok(id) => tracing::info!(job = id, folders = pending.len(), "watcher: scan started"),
            Err(StartError::AlreadyRunning(_)) => return true,
            Err(e) => tracing::error!(error = ?e, "watcher: cannot start the scan"),
        }
        pending.clear();
        false
    }
}

/// Logs why the watcher is off; the nightly scan goes on.
fn off(e: &notify::Error) {
    if matches!(e.kind, ErrorKind::MaxFilesWatch) {
        tracing::warn!(
            "too many folders to watch: the file watcher is off, the nightly scan goes on; \
             raise the limit with `sudo sysctl fs.inotify.max_user_watches=524288`"
        );
    } else {
        tracing::warn!(error = %e, "cannot watch the music folder: the nightly scan goes on");
    }
}

/// The album folder of the changed `path`, relative to `root`; None for a path the scan skips.
/// A path that is gone and not audio may have been a folder: that folder.
fn folder_of(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?.to_str()?;
    let skipped = |name: &str| name.starts_with('.') || SKIPPED_DIRS.contains(&name);
    if relative.split('/').any(skipped) {
        return None;
    }
    let dir = if is_audio(relative) || path.is_file() {
        dir_of(relative)
    } else {
        relative
    };
    Some(album_dir(dir).to_owned())
}

fn audiobook_folder_of(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?.to_str()?;
    if relative
        .split('/')
        .any(|name| name.starts_with('.') || SKIPPED_DIRS.contains(&name))
    {
        return None;
    }
    let cover = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| {
            ["cover", "folder", "front"]
                .iter()
                .any(|name| stem.eq_ignore_ascii_case(name))
        });
    if is_audiobook_audio(relative) || cover {
        Some(dir_of(relative).to_owned())
    } else if path.is_file() {
        None
    } else {
        Some(relative.to_owned())
    }
}

#[cfg(test)]
mod tests;

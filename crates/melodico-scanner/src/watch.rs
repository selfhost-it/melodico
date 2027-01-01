//! The file watcher: a change in the music folder starts a partial scan of the album
//! folders it touched, once the folder has been quiet for [`DEBOUNCE`]. When the disk of the folder is
//! mounted again, it watches the folder again.

use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use melodico_core::db::Db;
use melodico_core::jobs::{Jobs, StartError, Trigger};
use notify::event::ModifyKind;
use notify::{ErrorKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};
use serde::Serialize;
use serde_json::json;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep_until};

use crate::KIND;
use crate::folders::album_dir;
use crate::walk::{SKIPPED_DIRS, is_audio, is_audiobook_audio};
use crate::write::dir_of;

/// The setting that turns the watcher off with `false`; read at start.
pub const SETTING: &str = "scan.watch";
/// How long after the last change the scan starts.
pub const DEBOUNCE: Duration = Duration::from_secs(2);
/// How often the watcher looks at the folder itself: no event tells that a disk was mounted on it.
const LOOK: Duration = Duration::from_secs(5);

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
    /// The music folder is missing or empty, as when its disk is not mounted: the watcher waits for it.
    Waiting,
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
    let ended = match Watcher::start(root, jobs, status.clone()).await {
        Ok(mut watcher) => {
            watcher.audiobooks = audiobooks;
            watcher.run(stop).await
        }
        Err(e) => Some(e),
    };
    if let Some(e) = ended {
        status.set(State::Failed);
        off(&e);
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
    status: Status,
    audiobooks: bool,
    /// The device and inode of the folder watched: a disk mounted at `root`, or unmounted, puts another
    /// folder there.
    folder: Option<(u64, u64)>,
    events: UnboundedReceiver<notify::Result<Event>>,
    /// None while nothing is watched.
    watches: Option<RecommendedWatcher>,
}

impl Watcher {
    /// Watches every folder under `root`; without `root`, [`Watcher::run`] waits for it.
    ///
    /// # Errors
    /// More folders than the system can watch.
    pub async fn start(root: PathBuf, jobs: Jobs, status: Status) -> notify::Result<Self> {
        let mut watcher = Self {
            root,
            jobs,
            status,
            audiobooks: false,
            folder: None,
            events: unbounded_channel().1,
            watches: None,
        };
        watcher.look().await?;
        Ok(watcher)
    }

    /// Looks at the folder, and watches it if it is not the one watched so far. True if it did.
    async fn look(&mut self) -> notify::Result<bool> {
        let before = self.status.get();
        let found = folder_at(self.root.clone()).await;
        let folder = found.map(|(folder, _)| folder);
        let another = folder != self.folder;
        if another {
            self.folder = folder;
            self.watches = None;
        }
        // A temporary error adding the watches can pass without a change of device or inode.
        let install = folder.is_some() && self.watches.is_none();
        if install {
            if another {
                self.status.set(State::Starting);
            }
            match watches_of(self.root.clone()).await {
                Ok((watches, events)) => {
                    self.watches = Some(watches);
                    self.events = events;
                }
                Err(e) if matches!(e.kind, ErrorKind::MaxFilesWatch) => return Err(e),
                Err(e) if another => off(&e),
                Err(_) => {} // Still failing. Avoid logging the same warning every five seconds.
            }
        }
        let state = match found {
            Some((_, false)) if self.watches.is_some() => State::Running,
            Some((_, false)) => State::Failed,
            _ => State::Waiting,
        };
        self.status.set(state);
        if another || state != before {
            let path = self.root.display();
            match state {
                State::Running => tracing::info!(%path, "watching library folder"),
                State::Waiting => {
                    tracing::warn!(%path, "library folder missing or empty: the file watcher waits for it");
                }
                _ => {}
            }
        }
        Ok(install && self.watches.is_some())
    }

    /// Gathers the album folders that change and scans them [`DEBOUNCE`] after the last change,
    /// until `stop`; the error that stopped it before, past the limit of the system.
    pub async fn run(mut self, stop: impl Future<Output = ()>) -> Option<notify::Error> {
        tokio::pin!(stop);
        let mut pending = BTreeSet::new();
        let mut due = None;
        let mut look = Instant::now() + LOOK;
        loop {
            tokio::select! {
                () = &mut stop => return None,
                event = self.events.recv(), if self.watches.is_some() => match event {
                    None => {
                        self.folder = None;
                        self.watches = None;
                    }
                    Some(Ok(event)) if matches!(event.kind, EventKind::Access(_)) => {}
                    Some(Ok(event)) => {
                        let before = pending.len();
                        pending.extend(event.paths.iter().filter_map(|p| {
                            if anonymous_write(&event, p) { return None; }
                            if self.audiobooks { audiobook_folder_of(&self.root, p) }
                            else { folder_of(&self.root, p) }
                        }));
                        if pending.len() > before || due.is_some() {
                            due = Some(Instant::now() + DEBOUNCE);
                        }
                        // Its watches went with it, even if the same folder comes back at once.
                        if is_gone(&self.root, &event) {
                            self.folder = None;
                            look = Instant::now();
                        }
                    }
                    Some(Err(e)) if matches!(e.kind, ErrorKind::MaxFilesWatch) => return Some(e),
                    Some(Err(e)) => tracing::warn!(error = %e, "file watcher"),
                },
                () = sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => {
                    due = self.scan(&mut pending).await.then(|| Instant::now() + DEBOUNCE);
                }
                () = sleep_until(look) => {
                    match self.look().await {
                        // What changed without watches sent no event: scan the whole folder.
                        Ok(true) => {
                            pending.insert(String::new());
                            due = Some(Instant::now() + DEBOUNCE);
                        }
                        Ok(false) => {}
                        Err(e) => return Some(e),
                    }
                    look = Instant::now() + LOOK;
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
        let outcome = self.jobs.start_with(KIND, Trigger::Watcher, folders).await;
        melodico_core::metrics::metrics().watcher_batch(match &outcome {
            Ok(_) => "scheduled",
            Err(StartError::AlreadyRunning(_)) => "merged",
            Err(StartError::Unknown) => "ignored",
            Err(StartError::Db(_)) => "error",
        });
        match outcome {
            Ok(id) => tracing::info!(job = id, folders = pending.len(), "watcher: scan started"),
            Err(StartError::AlreadyRunning(_)) => return true,
            Err(e) => tracing::error!(error = ?e, "watcher: cannot start the scan"),
        }
        pending.clear();
        false
    }
}

/// The device and inode of the folder at `root` and whether it is empty, or None without one. In a
/// thread of its own: a dead network disk can hold it, and the end of the runtime waits for blocking tasks.
async fn folder_at(root: PathBuf) -> Option<((u64, u64), bool)> {
    let (sender, found) = oneshot::channel();
    std::thread::spawn(move || {
        let found = std::fs::metadata(&root).map(|folder| {
            let empty = std::fs::read_dir(&root).is_ok_and(|mut entries| entries.next().is_none());
            ((folder.dev(), folder.ino()), empty)
        });
        let _ = sender.send(found.ok());
    });
    found.await.ok().flatten()
}

/// Watches every folder under `root`: one watch each, long for a large library.
async fn watches_of(
    root: PathBuf,
) -> notify::Result<(RecommendedWatcher, UnboundedReceiver<notify::Result<Event>>)> {
    let (sender, events) = unbounded_channel();
    let watches = tokio::task::spawn_blocking(move || {
        let mut watcher = notify::recommended_watcher(move |event| {
            let _ = sender.send(event);
        })?;
        watcher.watch(&root, RecursiveMode::Recursive)?;
        Ok::<_, notify::Error>(watcher)
    })
    .await
    .map_err(|e| notify::Error::generic(&e.to_string()))??;
    Ok((watches, events))
}

/// True if `event` tells that `root` itself was unmounted, deleted or moved away. Lost events count too:
/// the unmount of a large library sends more than the system queues.
fn is_gone(root: &Path, event: &Event) -> bool {
    let gone = matches!(
        event.kind,
        EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    );
    gone && event.paths.iter().any(|path| path == root) || event.need_rescan()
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

// Linux reports writes to anonymous temporary files with the synthetic
// name "#<inode>". Only data events are synthetic here. A real album named
// "#123" still has creation, deletion and rename events.
fn anonymous_write(event: &Event, path: &Path) -> bool {
    matches!(event.kind, EventKind::Modify(ModifyKind::Data(_)))
        && path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix('#'))
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// The album folder of the changed `path`, relative to `root`; None for a path the scan skips.
/// A path that is gone and not audio may have been a folder: that folder.
fn folder_of(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?.to_str()?;
    if relative.starts_with(".melodico") {
        return crate::artists::shared::event(relative);
    }
    let skipped = |name: &str| name.starts_with('.') || SKIPPED_DIRS.contains(&name);
    if relative.split('/').any(skipped) {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    if name.starts_with("melodico.json.")
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
    {
        return None;
    }
    let dir = if is_audio(relative)
        || name == "artist.jpg"
        || name == melodico_core::collection::FILE_NAME
        || path.is_file()
    {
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
    // A book can refer to an image with any supported filename.
    // Infer the parent even after deletion when is_file() is already false.
    if is_audiobook_audio(relative)
        || crate::covers::image_path(relative)
        || path.file_name()? == melodico_core::collection::FILE_NAME
    {
        Some(dir_of(relative).to_owned())
    } else if path.is_file() {
        None
    } else {
        Some(relative.to_owned())
    }
}

#[cfg(test)]
mod tests;

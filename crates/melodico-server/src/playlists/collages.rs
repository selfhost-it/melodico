//! The collage of each playlist: made again in the background once its tracks stop
//! changing for one second, from the covers of its first albums, and saved in
//! `data_dir/playlists/covers`. Every collage is checked at start and after each scan, which can
//! change the covers or the available tracks. The worker reuses a collage when the last render
//! had no read errors and the inputs have not changed. Files no playlist uses go after each round.
//! See docs/playlists.md.

mod pending;

use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime};

use melodico_core::db::Db;
use melodico_core::events::{Audience, Event, Events};
use melodico_core::metrics::caches::{Cache, Completion, Reuse, collage_invalidated};
use melodico_core::playlists::{self, AlbumCover, CoverFile};
use melodico_media::images::playlist;
use melodico_scanner::covers;
use serde_json::json;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio_util::sync::CancellationToken;

use crate::images::{COVERS_DIR, read_cover};

use pending::Pending;

/// A file younger than this is never removed: an upload may be about to use it.
const GRACE: Duration = Duration::from_mins(10);

/// Asks for collages. Clones share the worker.
#[derive(Clone)]
pub struct Collages(Weak<Pending>);

/// The collages the worker made, by playlist: the hash of its album covers and the collage.
type Made = HashMap<i64, (String, Option<CoverFile>)>;

struct Rendered {
    cover: Option<CoverFile>,
    complete: bool,
}

/// What the worker needs.
struct Worker {
    db: Db,
    events: Events,
    music_dir: Option<PathBuf>,
    data_dir: PathBuf,
}

impl Collages {
    /// Starts the worker, and asks it for every collage now and after each scan; both stop with
    /// `stopping`.
    pub fn start(
        db: Db,
        events: Events,
        data_dir: &Path,
        music_dir: Option<PathBuf>,
        stopping: CancellationToken,
    ) -> Self {
        let pending = Arc::new(Pending::default());
        let collages = Self(Arc::downgrade(&pending));
        let scans = events.subscribe();
        tokio::spawn(collages.clone().follow(db.clone(), scans, stopping.clone()));
        let worker = Worker {
            db,
            events,
            music_dir,
            data_dir: data_dir.to_path_buf(),
        };
        tokio::spawn(async move {
            tokio::select! {
                () = run(worker, pending) => {}
                () = stopping.cancelled() => {}
            }
        });
        collages
    }

    /// The tracks or the cover of the playlist `id` changed, or it is gone: its collage is made
    /// again soon, and unused files go.
    pub fn schedule(&self, id: i64) {
        // The worker is gone only when the server stops.
        if let Some(pending) = self.0.upgrade() {
            pending.schedule(id);
        }
    }

    /// Asks for every collage: at start, for those missing or stale after an upgrade or a stop,
    /// then after each scan and at each local midnight, when the tracks of the smart playlists
    /// change with the date. An unchanged collage changes nothing (`set_collage`).
    async fn follow(
        self,
        db: Db,
        mut events: broadcast::Receiver<Event>,
        stopping: CancellationToken,
    ) {
        loop {
            match playlists::collage_playlists(&db).await {
                Ok(ids) => ids.into_iter().for_each(|id| self.schedule(id)),
                Err(e) => tracing::warn!(error = ?e, "playlist covers: cannot list the collages"),
            }
            loop {
                let event = tokio::select! {
                    () = stopping.cancelled() => return,
                    () = tokio::time::sleep(playlists::smart::until_midnight()) => break,
                    event = events.recv() => event,
                };
                match event {
                    Ok(event) if scan_ended(&event) => break,
                    // It may have missed the end of a scan.
                    Err(RecvError::Lagged(_)) => break,
                    Err(RecvError::Closed) => return,
                    Ok(_) => {}
                }
            }
        }
    }
}

/// True for the end of a scan (`job.finished` of kind `scan`).
fn scan_ended(event: &Event) -> bool {
    event.name == "job.finished"
        && serde_json::from_str::<serde_json::Value>(&event.data)
            .is_ok_and(|data| data["kind"] == melodico_scanner::KIND)
}

async fn run(worker: Worker, pending: Arc<Pending>) {
    let mut made = Made::new();
    worker.sweep().await;
    loop {
        for id in pending.next().await {
            if let Err(e) = worker.make(id, &mut made).await {
                tracing::warn!(playlist = id, error = %e, "cannot make the collage of a playlist");
            }
        }
        worker.sweep().await;
    }
}

impl Worker {
    /// Makes the collage of the playlist `id` if its cover is the collage, and tells its views.
    /// With the same album covers as the one in `made`, and its file still there, that one.
    async fn make(&self, id: i64, made: &mut Made) -> Result<(), String> {
        let Some(albums) = playlists::collage_albums(&self.db, id)
            .await
            .map_err(|e| format!("{e:?}"))?
        else {
            if made.remove(&id).is_some() {
                collage_invalidated();
            }
            return Ok(());
        };
        let key = inputs(&albums);
        let same = made
            .get(&id)
            .filter(|(k, _)| *k == key)
            .map(|(_, c)| c.clone());
        let cover = match same {
            Some(cover) if self.kept(cover.as_ref()).await => {
                Cache::Collage.lookup(if cover.is_some() {
                    Reuse::Hit
                } else {
                    Reuse::Negative
                });
                cover
            }
            _ => {
                Cache::Collage.lookup(if made.contains_key(&id) {
                    Reuse::Invalid
                } else {
                    Reuse::Miss
                });
                let Rendered { cover, complete } = self.render(albums).await?;
                if complete {
                    if made.insert(id, (key, cover.clone())).is_some() {
                        collage_invalidated();
                    }
                } else {
                    // A skipped source can return with the same hash before the next scan.
                    if made.remove(&id).is_some() {
                        collage_invalidated();
                    }
                }
                cover
            }
        };
        let changed = playlists::set_collage(&self.db, id, cover.as_ref())
            .await
            .map_err(|e| format!("{e:?}"))?;
        if let Some((owner, change)) = changed {
            let audience = if change.shared {
                Audience::All
            } else {
                Audience::User(owner)
            };
            self.events
                .publish("playlist.changed", audience, &json!({ "id": id }));
        }
        Ok(())
    }

    /// True if the collage `cover` still has its file: the sweep may have removed it.
    async fn kept(&self, cover: Option<&CoverFile>) -> bool {
        let Some(cover) = cover else { return true };
        let path = self.data_dir.join(COVERS_DIR).join(&cover.reference);
        tokio::fs::try_exists(path).await.unwrap_or(false)
    }

    /// Reads covers on demand, skipping missing or changed sources, and saves the collage.
    async fn render(&self, albums: Vec<AlbumCover>) -> Result<Rendered, String> {
        let (music_dir, data_dir) = (self.music_dir.clone(), self.data_dir.clone());
        tokio::task::spawn_blocking(move || {
            let build = Cache::Collage.build();
            let mut complete = true;
            let images = albums.iter().filter_map(|a| {
                let read = read_cover(
                    music_dir.as_deref(),
                    &data_dir,
                    &a.source,
                    &a.reference,
                    &a.hash,
                );
                read.inspect_err(|e| {
                    complete = false;
                    tracing::debug!(cover = %a.reference, error = %e, "collage: a cover cannot be read");
                })
                .ok()
            });
            let cover = playlist::collage(images)
                .map_err(|e| e.to_string())
                .and_then(|jpeg| jpeg.map(|jpeg| save(&data_dir.join(COVERS_DIR), &jpeg))
                .transpose().map_err(|e|e.to_string()));
            build.finish(if cover.is_ok() && complete { Completion::Ok } else { Completion::Error });
            Ok(Rendered { cover:cover?, complete })
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Removes the cover files no playlist uses, but those younger than [`GRACE`].
    async fn sweep(&self) {
        let used = match playlists::cover_files(&self.db).await {
            Ok(used) => used.into_iter().collect::<BTreeSet<_>>(),
            Err(e) => {
                tracing::warn!(error = ?e, "playlist covers: cannot list the files in use");
                return;
            }
        };
        let dir = self.data_dir.join(COVERS_DIR);
        let swept = tokio::task::spawn_blocking(move || sweep(&dir, &used)).await;
        if let Ok(Err(e)) = swept {
            tracing::warn!(error = %e, "playlist covers: cannot remove unused files");
        }
    }
}

/// The hash of the album covers of a collage: a scan that changed none of them, as most partial
/// scans of the file watcher, leaves the collage as it is without decoding them again.
fn inputs(albums: &[AlbumCover]) -> String {
    covers::hash(format!("{albums:?}").as_bytes())
}

/// Saves the image `jpeg` in `dir` as `<hash>.jpg`, through a hidden file: a request never
/// reads half a cover. Its name and hash.
pub(crate) fn save(dir: &Path, jpeg: &[u8]) -> io::Result<CoverFile> {
    let hash = covers::hash(jpeg);
    let reference = format!("{hash}.jpg");
    std::fs::create_dir_all(dir)?;
    let nonce = getrandom::u64().map_err(|e| io::Error::other(e.to_string()))?;
    let part = dir.join(format!(".{reference}.{nonce}.part"));
    std::fs::write(&part, jpeg)?;
    std::fs::rename(&part, dir.join(&reference))?;
    Ok(CoverFile { reference, hash })
}

/// Removes the files of `dir` not in `used` and older than [`GRACE`].
fn sweep(dir: &Path, used: &BTreeSet<String>) -> io::Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    let old = SystemTime::now() - GRACE;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let modified = entry.metadata()?.modified()?;
        if !used.contains(&name) && modified < old {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

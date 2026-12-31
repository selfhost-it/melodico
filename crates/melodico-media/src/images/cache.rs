//! The cache of the images on disk, with a ceiling: past it, the images used least recently go.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use melodico_core::metrics::{caches::image_evicted, metrics};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

/// Past the ceiling, images go until the cache is down to this share of it, so that the next
/// images do not each start an eviction.
const AFTER_EVICTION: (u64, u64) = (9, 10);

pub(super) struct Cache {
    dir: PathBuf,
    max_bytes: u64,
    /// The bytes of the images in `dir`.
    total: Mutex<u64>,
    writers: Mutex<HashMap<String, Queue>>,
    #[cfg(test)]
    reads: AtomicU64,
}

#[derive(Default)]
struct Queue {
    turn: Arc<AsyncMutex<()>>,
    /// Includes the current producer and every request waiting for this variant.
    users: usize,
}

/// Register before awaiting the per-variant mutex so cancellation also releases the key.
pub(super) struct Writer {
    cache: Arc<Cache>,
    name: String,
    turn: Option<OwnedMutexGuard<()>>,
}

impl Drop for Writer {
    fn drop(&mut self) {
        let mut writers = self
            .cache
            .writers
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(queue) = writers.get_mut(&self.name) {
            queue.users -= 1;
            if queue.users == 0 {
                writers.remove(&self.name);
            }
        }
    }
}

impl Cache {
    /// The cache in `dir`, at most `max_bytes`. The images already there count.
    pub(super) fn new(dir: PathBuf, max_bytes: u64) -> Self {
        let total = entries(&dir).iter().map(|e| e.1).sum();
        metrics().cache_bytes("images", total);
        Self {
            dir,
            max_bytes,
            total: Mutex::new(total),
            writers: Mutex::default(),
            #[cfg(test)]
            reads: AtomicU64::default(),
        }
    }

    /// Hand off to just one waiter, even if every load fails or eviction removes every result.
    pub(super) async fn writer(self: &Arc<Self>, name: &str) -> Writer {
        let turn = {
            let mut writers = self.writers.lock().unwrap_or_else(PoisonError::into_inner);
            let queue = writers.entry(name.to_owned()).or_default();
            queue.users += 1;
            queue.turn.clone()
        };
        let mut writer = Writer {
            cache: self.clone(),
            name: name.to_owned(),
            turn: None,
        };
        writer.turn = Some(turn.lock_owned().await);
        writer
    }

    /// The image `name`, if the cache has it; it counts as used now.
    #[cfg(test)]
    pub(super) fn read(&self, name: &str) -> Option<Vec<u8>> {
        self.load(name).ok()
    }

    pub(super) fn load(&self, name: &str) -> io::Result<Vec<u8>> {
        let path = self.dir.join(name);
        #[cfg(test)]
        self.reads.fetch_add(1, Ordering::Relaxed);
        let mut file = File::open(&path)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        // Touch the file we read, even if an eviction has since reused the name.
        if let Err(e) = file.set_modified(SystemTime::now()) {
            tracing::warn!(path = %path.display(), error = %e, "cannot touch a cached image");
        }
        Ok(bytes)
    }

    /// Keeps `bytes` as the image `name`, then evicts past the ceiling. A failure is logged: the
    /// image is served all the same.
    pub(super) fn store(&self, name: &str, bytes: &[u8]) {
        if let Err(e) = self.write(name, bytes) {
            tracing::warn!(dir = %self.dir.display(), error = %e, "cannot cache an image");
        }
    }

    /// The bytes of the images in the cache.
    pub(super) fn size(&self) -> u64 {
        *self.total.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the image whole or not at all: to a hidden file, then renamed.
    fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(&self.dir)?;
        let temp = self.dir.join(format!(
            ".{name}.{}.{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&temp, bytes)
            .and_then(|()| self.publish(&temp, name, bytes.len() as u64))
            .inspect_err(|_| {
                fs::remove_file(&temp).ok();
            })
    }

    /// An eviction must see both the rename and the change to the total, never just one of them.
    fn publish(&self, temp: &Path, name: &str, bytes: u64) -> io::Result<()> {
        let mut total = self.total.lock().unwrap_or_else(PoisonError::into_inner);
        let path = self.dir.join(name);
        let previous = match fs::metadata(&path) {
            Ok(meta) => meta.len(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
            Err(e) => return Err(e),
        };
        fs::rename(temp, path)?;
        *total = total.saturating_sub(previous) + bytes;
        if *total > self.max_bytes {
            *total = self.evict();
        }
        metrics().cache_bytes("images", *total);
        Ok(())
    }

    /// Removes the images used least recently until the cache is down to [`AFTER_EVICTION`] of
    /// the ceiling; the bytes left.
    fn evict(&self) -> u64 {
        let mut images = entries(&self.dir);
        images.sort_by_key(|e| e.2);
        let mut total: u64 = images.iter().map(|e| e.1).sum();
        let target = self.max_bytes / AFTER_EVICTION.1 * AFTER_EVICTION.0;
        for (path, bytes, _) in images {
            if total <= target {
                break;
            }
            match fs::remove_file(&path) {
                Ok(()) => {
                    total -= bytes;
                    image_evicted();
                }
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "cannot evict an image");
                }
            }
        }
        total
    }
}

/// The images in `dir`, with their bytes and time: its files only, not those being written nor
/// those of the folders inside, such as the radio logos.
fn entries(dir: &std::path::Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    read.filter_map(Result::ok)
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(fs::Metadata::is_file)?;
            Some((e.path(), meta.len(), meta.modified().ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests;

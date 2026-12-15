//! The cache of the images on disk, with a ceiling: past it, the images used least recently go.

use std::fs::{self, File};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use melodico_core::metrics::metrics;

/// Past the ceiling, images go until the cache is down to this share of it, so that the next
/// images do not each start an eviction.
const AFTER_EVICTION: (u64, u64) = (9, 10);

pub(super) struct Cache {
    dir: PathBuf,
    max_bytes: u64,
    /// The bytes of the images in `dir`.
    total: Mutex<u64>,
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
        }
    }

    /// The image `name`, if the cache has it; it counts as used now.
    pub(super) fn read(&self, name: &str) -> Option<Vec<u8>> {
        let path = self.dir.join(name);
        let bytes = fs::read(&path).ok()?;
        // The time of the file says when it was used last: the eviction goes by it.
        if let Err(e) = File::options()
            .append(true)
            .open(&path)
            .and_then(|f| f.set_modified(SystemTime::now()))
        {
            tracing::warn!(path = %path.display(), error = %e, "cannot touch a cached image");
        }
        Some(bytes)
    }

    /// Keeps `bytes` as the image `name`, then evicts past the ceiling. A failure is logged: the
    /// image is served all the same.
    pub(super) fn store(&self, name: &str, bytes: &[u8]) {
        if let Err(e) = self.write(name, bytes) {
            tracing::warn!(dir = %self.dir.display(), error = %e, "cannot cache an image");
            return;
        }
        let mut total = self.total.lock().unwrap_or_else(PoisonError::into_inner);
        *total += bytes.len() as u64;
        if *total > self.max_bytes {
            *total = self.evict();
        }
        metrics().cache_bytes("images", *total);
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
        fs::write(&temp, bytes)?;
        fs::rename(&temp, self.dir.join(name)).inspect_err(|_| {
            fs::remove_file(&temp).ok();
        })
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
                Ok(()) => total -= bytes,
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

//! Reading and writing the files of the archive.

use std::ffi::OsString;
use std::io::{self, ErrorKind, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use melodico_core::metrics::caches::Reuse;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

/// Numbers the temporary files, so two writers of the same file do not share one.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// The value that `parse` reads from the JSON in `file`, or `None` when the file is missing or
/// damaged: the caller downloads it again.
pub(super) async fn read_json<T>(
    file: &Path,
    parse: impl FnOnce(&Value) -> Result<T, serde_json::Error>,
) -> Option<T> {
    let bytes = match tokio::fs::read(file).await {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            Reuse::Miss.metadata();
            return None;
        }
        Err(e) => {
            Reuse::Error.metadata();
            tracing::warn!(file = %file.display(), error = %e, "archive: cannot read, downloading again");
            return None;
        }
    };
    let parsed = serde_json::from_slice(&bytes).and_then(|raw: Value| parse(&raw));
    if let Err(e) = &parsed {
        Reuse::Invalid.metadata();
        tracing::warn!(file = %file.display(), error = %e, "archive: damaged file, downloading it again");
    }
    parsed.ok()
}

/// Writes `bytes` to a temporary file next to `file`, then renames it to `file`: a reader never
/// sees half a file.
pub(super) async fn write_atomic(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let storage = |e: std::io::Error| format!("{}: {e}", file.display());
    if let Some(dir) = file.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(storage)?;
    }
    let mut part = OsString::from(file);
    part.push(format!(".{}.part", NEXT.fetch_add(1, Ordering::Relaxed)));
    let part = PathBuf::from(part);
    let written = match tokio::fs::write(&part, bytes).await {
        Ok(()) => tokio::fs::rename(&part, file).await,
        Err(e) => Err(e),
    };
    if written.is_err() {
        tokio::fs::remove_file(&part).await.ok();
    }
    written.map_err(storage)
}

/// Whether `bytes` look like a whole JPEG image: the start (SOI) and end (EOI) markers.
// shortcut: no full decode, a damaged middle passes; the image service decodes it.
pub(super) fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]) && bytes.ends_with(&[0xFF, 0xD9])
}

/// The first 3 and the last 2 bytes of `file`, all that [`is_jpeg`] checks: each request for an image
/// checks its file, so it does not read all of it.
pub(super) async fn ends(file: &Path) -> io::Result<[u8; 5]> {
    let mut file = tokio::fs::File::open(file).await?;
    let mut ends = [0; 5];
    file.read_exact(&mut ends[..3]).await?;
    file.seek(SeekFrom::End(-2)).await?;
    file.read_exact(&mut ends[3..]).await?;
    Ok(ends)
}

#[cfg(test)]
mod tests;

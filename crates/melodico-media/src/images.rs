//! The image service: album covers, and the images of artists and playlists, resized
//! to a few sizes, encoded as WebP for the web app or JPEG for the apps, and kept in a cache on disk
//! (`cache/images/<hash>-<size>.<ext>`). The cache has a ceiling: past it, the images used least
//! recently go first. The source is read only when the cache lacks the image. See docs/images.md.

mod cache;
pub mod playlist;
mod render;

use std::fmt;
use std::io;
use std::path::Path;
use std::sync::Arc;

use melodico_core::metrics::caches::{Cache as Kind, Completion, Reuse};
use tokio::sync::Semaphore;

pub use render::{BACKGROUND_DECODES, MAX_PIXELS, background_permit, decode, dimensions, permit};

use cache::Cache;

/// The sizes served: the longest side, in pixels.
pub const SIZES: [u32; 5] = [64, 128, 256, 512, 1024];

/// The format of an image served.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// For the web app.
    WebP,
    /// For the apps of the Subsonic API.
    Jpeg,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::WebP => "webp",
            Format::Jpeg => "jpg",
        }
    }

    // Check framing in constant time without decoding a hit again.
    fn framed(self, data: &[u8]) -> bool {
        match self {
            Self::Jpeg => data.starts_with(&[255, 216, 255]) && data.ends_with(&[255, 217]),
            Self::WebP => {
                data.len() >= 12
                    && data.starts_with(b"RIFF")
                    && &data[8..12] == b"WEBP"
                    && u32::from_le_bytes(data[4..8].try_into().expect("checked length")) as usize
                        == data.len() - 8
            }
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Format::WebP => "image/webp",
            Format::Jpeg => "image/jpeg",
        }
    }
}

/// Why an image cannot be served.
#[derive(Debug)]
pub enum Error {
    /// The source cannot be read.
    Source(io::Error),
    /// The source has more than [`MAX_PIXELS`] pixels: it is not decoded.
    TooLarge { width: u32, height: u32 },
    /// The source is not an image melodico reads, or the request is not valid.
    Invalid(String),
    /// The work failed.
    Internal(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Source(e) => write!(f, "cannot read the source: {e}"),
            Error::TooLarge { width, height } => write!(
                f,
                "{width}×{height} pixels: more than {MAX_PIXELS}, not decoded"
            ),
            Error::Invalid(e) => write!(f, "not a valid image: {e}"),
            Error::Internal(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Images the cache lacks, made at once: each holds its source, up to 32 MiB, while it waits for a
/// decode. As many as the decodes, so more would only wait there.
const MISSES_AT_ONCE: usize = 4;

/// The image service.
pub struct Images {
    cache: Arc<Cache>,
    /// [`MISSES_AT_ONCE`] permits to read a source and make an image of it.
    misses: Arc<Semaphore>,
}

impl Images {
    /// The service, with its cache in `{data_dir}/cache/images`, at most `max_bytes`.
    pub fn new(data_dir: &Path, max_bytes: u64) -> Self {
        Self {
            cache: Arc::new(Cache::new(data_dir.join("cache/images"), max_bytes)),
            misses: Arc::new(Semaphore::new(MISSES_AT_ONCE)),
        }
    }

    /// The image of hash `hash` (lowercase hex, the hash of the source) at `size` (one of
    /// [`SIZES`]) in `format`: from the cache, else made from the source `load` reads, and cached.
    /// An image smaller than `size` keeps its size.
    pub async fn get<F>(
        &self,
        hash: &str,
        size: u32,
        format: Format,
        load: F,
    ) -> Result<Vec<u8>, Error>
    where
        F: FnOnce() -> io::Result<Vec<u8>> + Send + 'static,
    {
        self.get_for(Kind::Cover, hash, size, format, load).await
    }

    /// The caller identifies the use. Keys and publication remain shared by hash.
    pub async fn get_for<F>(
        &self,
        kind: Kind,
        hash: &str,
        size: u32,
        format: Format,
        load: F,
    ) -> Result<Vec<u8>, Error>
    where
        F: FnOnce() -> io::Result<Vec<u8>> + Send + 'static,
    {
        // The hash names a file: hex only, so the path stays in the cache.
        if hash.is_empty() || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(Error::Invalid(format!("hash {hash:?}")));
        }
        if !SIZES.contains(&size) {
            return Err(Error::Invalid(format!("size {size}")));
        }
        let internal = |e: &dyn fmt::Display| Error::Internal(e.to_string());
        let cache = self.cache.clone();
        let name = format!("{hash}-{size}.{}", format.extension());
        let read = |last: bool| {
            let (cache, name) = (cache.clone(), name.clone());
            tokio::task::spawn_blocking(move || {
                let found = cache.load(&name);
                let result = match &found {
                    Ok(bytes) if format.framed(bytes) => Reuse::Hit,
                    Ok(_) => Reuse::Invalid,
                    Err(_) if !last => return None,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => Reuse::Miss,
                    Err(_) => Reuse::Error,
                };
                kind.lookup(result);
                found.ok()
            })
        };
        if let Some(bytes) = read(false).await.map_err(|e| internal(&e))? {
            return Ok(bytes);
        }
        let writer = kind.wait_for(cache.writer(&name)).await;
        // A previous producer may have filled the cache. Check once at the head of the
        // queue, before taking a miss permit. Only this writer can publish the variant now.
        if let Some(bytes) = read(true).await.map_err(|e| internal(&e))? {
            return Ok(bytes);
        }
        // A request dropped while it waits here starts no work.
        let turn = self.misses.clone().acquire_owned().await;
        let turn = turn.map_err(|e| internal(&e))?;
        tokio::task::spawn_blocking(move || {
            // A cancelled request leaves both guards with the work until publication.
            let _writer = writer;
            let _turn = turn;
            let build = kind.build();
            let result = load()
                .map_err(Error::Source)
                .and_then(|source| render::render(&source, size, format))
                .inspect(|bytes| cache.store(&name, bytes));
            build.finish(if result.is_ok() {
                Completion::Ok
            } else {
                Completion::Error
            });
            result
        })
        .await
        .map_err(|e| internal(&e))?
    }

    /// The bytes the cache takes now.
    pub fn cache_size(&self) -> u64 {
        self.cache.size()
    }
}

#[cfg(test)]
mod tests;

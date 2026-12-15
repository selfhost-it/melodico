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

pub use render::{MAX_PIXELS, background_permit, decode, dimensions, permit};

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

/// The image service.
pub struct Images {
    cache: Arc<Cache>,
}

impl Images {
    /// The service, with its cache in `{data_dir}/cache/images`, at most `max_bytes`.
    pub fn new(data_dir: &Path, max_bytes: u64) -> Self {
        Self {
            cache: Arc::new(Cache::new(data_dir.join("cache/images"), max_bytes)),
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
        // The hash names a file: hex only, so the path stays in the cache.
        if hash.is_empty() || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(Error::Invalid(format!("hash {hash:?}")));
        }
        if !SIZES.contains(&size) {
            return Err(Error::Invalid(format!("size {size}")));
        }
        let cache = self.cache.clone();
        let name = format!("{hash}-{size}.{}", format.extension());
        tokio::task::spawn_blocking(move || {
            if let Some(bytes) = cache.read(&name) {
                return Ok(bytes);
            }
            let source = load().map_err(Error::Source)?;
            let bytes = render::render(&source, size, format)?;
            cache.store(&name, &bytes);
            Ok(bytes)
        })
        .await
        .map_err(|e| Error::Internal(e.to_string()))?
    }

    /// The bytes the cache takes now.
    pub fn cache_size(&self) -> u64 {
        self.cache.size()
    }
}

#[cfg(test)]
mod tests;

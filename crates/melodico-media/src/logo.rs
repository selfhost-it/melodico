//! Station logos. A logo is an external URL: the browser loading it would show the
//! listener's IP to the station and break the CSP. So the server downloads it when someone looks
//! at the station, through the SSRF protection of [`crate::outbound`], within limits of size and
//! type, re-encodes it as a PNG of at most 128 pixels and keeps it in a cache. Without a logo the
//! station gets a placeholder with its initials.

mod placeholder;

use std::collections::HashMap;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, Weak};
use std::time::Duration;

use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use melodico_core::metrics::caches::{Cache, Completion, Reuse};
use reqwest::header::CONTENT_TYPE;
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, Semaphore};
use url::Url;

use crate::outbound::Outbound;

pub use placeholder::placeholder;

/// The largest logo downloaded.
pub const MAX_BYTES: usize = 1 << 20;
/// The largest side of a logo, in pixels, once re-encoded.
pub const SIZE: u32 = 128;
/// The largest side of a logo as downloaded: a bigger image is refused before it is decoded.
const MAX_SIDE: u32 = 2048;
/// The most bytes a decode allocates: the pixels of the largest logo, 16 bits a channel in RGBA.
const MAX_DECODED: u64 = 32 << 20;
/// The longest download of a logo.
const TIMEOUT: Duration = Duration::from_secs(15);
/// How long a logo that could not be had stays a placeholder before it is tried again.
const RETRY_AFTER: Duration = Duration::from_hours(24);
/// Logos decoded at once. A decode takes at most [`MAX_DECODED`] bytes of pixels (2048 pixels a
/// side, 16 bits a channel), so 4 take about 128 MiB whatever the number of requests. Downloads are
/// not bounded: each holds at most [`MAX_BYTES`], and a slow host must not delay the logos of other
/// hosts.
const AT_ONCE: usize = 4;

/// A logo to send.
#[derive(Debug, PartialEq, Eq)]
pub enum Logo {
    Png(Vec<u8>),
    /// An SVG image.
    Placeholder(String),
}

/// The logos of the stations, cached in a folder.
pub struct Logos {
    outbound: Outbound,
    dir: PathBuf,
    /// One lock for each logo being downloaded, by cache key: one download for each URL.
    downloads: std::sync::Mutex<HashMap<String, Weak<Mutex<()>>>>,
    /// [`AT_ONCE`] permits to decode.
    decodes: Arc<Semaphore>,
}

impl Logos {
    /// Logos of the catalog's stations, which may use public addresses only, cached in
    /// `{data_dir}/cache/images/radio`.
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        Ok(Self {
            outbound: Outbound::new(false)?,
            dir: data_dir.join("cache/images/radio"),
            downloads: std::sync::Mutex::default(),
            decodes: Arc::new(Semaphore::new(AT_ONCE)),
        })
    }

    /// The logo at `url` of the station `name`, from the cache or downloaded now; the
    /// placeholder when there is none or it cannot be had. The cache is keyed by the URL, so a
    /// station whose logo changes gets the new one.
    pub async fn get(&self, url: &str, name: &str) -> Logo {
        let url = url.trim();
        if url.is_empty() {
            return Logo::Placeholder(placeholder(name));
        }
        let digest = Sha256::digest(url.as_bytes());
        let key = hex::encode(digest);
        let png = self.dir.join(format!("{key}.png"));
        let failed = self.dir.join(format!("{key}.failed"));
        if let Some(logo) = cached(&png, &failed, name, false).await {
            return logo;
        }
        // Requests for the same logo wait here for the first one, then find it in the cache.
        let download = Cache::StationLogo
            .wait_for(self.download(&key).lock_owned())
            .await;
        if let Some(logo) = cached(&png, &failed, name, true).await {
            return logo;
        }
        // The download goes on in a task of its own, holding the lock, when the request is
        // dropped: its logo is cached, and the next request does not download it again.
        let (outbound, decodes, url) =
            (self.outbound.clone(), self.decodes.clone(), url.to_owned());
        let fetched = tokio::spawn(async move {
            let _download = download;
            let build = Cache::StationLogo.build();
            let mut timeout = false;
            let fetched = download_png(&outbound, &decodes, &url, &mut timeout).await;
            let saved = match &fetched {
                Ok(bytes) => save(&png, bytes).await,
                Err(_) => save(&failed, b"").await,
            };
            if let Err(e) = saved {
                tracing::warn!(error = %e, "cannot cache a station logo");
            }
            build.finish(if timeout {
                Completion::Timeout
            } else if fetched.is_ok() {
                Completion::Ok
            } else {
                Completion::Error
            });
            fetched
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
        match fetched {
            Ok(bytes) => Logo::Png(bytes),
            Err(e) => {
                tracing::debug!(error = %e, "no station logo");
                Logo::Placeholder(placeholder(name))
            }
        }
    }

    /// The lock of the download of the logo `key`, shared by the requests for it while any holds it.
    fn download(&self, key: &str) -> Arc<Mutex<()>> {
        let mut downloads = self
            .downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        downloads.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = downloads.get(key).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::default();
        downloads.insert(key.to_owned(), Arc::downgrade(&lock));
        lock
    }
}

/// Downloads the image at `url`, at most [`MAX_BYTES`], and re-encodes it with [`reencode`] once
/// it gets a permit of `decodes`, which the decode holds to its end even if this future is dropped.
pub async fn fetch(
    outbound: &Outbound,
    decodes: &Arc<Semaphore>,
    url: &str,
) -> Result<Vec<u8>, String> {
    download_png(outbound, decodes, url, &mut false).await
}

async fn download_png(
    outbound: &Outbound,
    decodes: &Arc<Semaphore>,
    url: &str,
    timeout: &mut bool,
) -> Result<Vec<u8>, String> {
    let url = Url::parse(url).map_err(|e| format!("{url}: {e}"))?;
    let mut failed = |e: reqwest::Error| {
        *timeout = e.is_timeout();
        e.without_url().to_string()
    };
    let mut response = outbound
        .get(&url)?
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(&mut failed)?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("status {status}"));
    }
    let too_large = || format!("larger than {MAX_BYTES} bytes");
    if response
        .content_length()
        .is_some_and(|length| u64::try_from(MAX_BYTES).is_ok_and(|max| length > max))
    {
        return Err(too_large());
    }
    if let Some(kind) = response.headers().get(CONTENT_TYPE) {
        let kind = kind.to_str().unwrap_or_default();
        if !(kind.starts_with("image/") || kind.starts_with("application/octet-stream")) {
            return Err(format!("{kind}: not an image"));
        }
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(&mut failed)? {
        if body.len() + chunk.len() > MAX_BYTES {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    let decode = decodes
        .clone()
        .acquire_owned()
        .await
        .map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || {
        let _decode = decode;
        reencode(&body)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The image in `bytes` (PNG, JPEG, GIF, WebP, ICO or BMP, at most 2048 pixels a side) as a PNG of
/// at most [`SIZE`] pixels a side. Re-encoding drops anything but the pixels.
pub fn reencode(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let not_image = |e: image::ImageError| format!("not an image: {e}");
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("not an image: {e}"))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED);
    reader.limits(limits);
    let image = reader.decode().map_err(not_image)?;
    let image = if image.width() > SIZE || image.height() > SIZE {
        image.thumbnail(SIZE, SIZE)
    } else {
        image
    };
    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(image.to_rgba8())
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|e| format!("cannot encode the logo: {e}"))?;
    Ok(png.into_inner())
}

/// The cached logo, or the placeholder of a logo that failed less than [`RETRY_AFTER`] ago.
async fn cached(png: &Path, failed: &Path, name: &str, last: bool) -> Option<Logo> {
    let cache = Cache::StationLogo;
    let read = tokio::fs::read(png).await;
    if let Ok(bytes) = read {
        let framed =
            bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.ends_with(b"IEND\xae\x42\x60\x82");
        cache.lookup(if framed { Reuse::Hit } else { Reuse::Invalid });
        return Some(Logo::Png(bytes));
    }
    let marker = tokio::fs::metadata(failed).await.and_then(|m| m.modified());
    if marker
        .as_ref()
        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < RETRY_AFTER))
    {
        cache.lookup(Reuse::Negative);
        return Some(Logo::Placeholder(placeholder(name)));
    }
    if last {
        let unavailable = |e: &io::Error| e.kind() != io::ErrorKind::NotFound;
        let result =
            if read.as_ref().is_err_and(unavailable) || marker.as_ref().is_err_and(unavailable) {
                Reuse::Error
            } else if marker.is_ok() {
                Reuse::Invalid
            } else {
                Reuse::Miss
            };
        cache.lookup(result);
    }
    None
}

/// Writes `bytes` to `path` through a file of its own, so a reader never sees half a file.
async fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let part = path.with_extension(format!("{}.part", NEXT.fetch_add(1, Ordering::Relaxed)));
    tokio::fs::write(&part, bytes).await?;
    tokio::fs::rename(&part, path).await
}

#[cfg(test)]
mod tests;

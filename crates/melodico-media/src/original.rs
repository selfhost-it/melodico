//! Original files as they are on disk: their type, their validators (`ETag`,
//! `Last-Modified`) and the part of them a request asks for with `Range`. The server sends that
//! part in chunks of [`CHUNK`] bytes, never the whole file from memory. See docs/streaming.md.

use std::io::{self, SeekFrom};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, Take};

/// The size of the chunks a file is sent in.
pub const CHUNK: usize = 64 * 1024;

/// The media type of a file of `container`, as the scanner names it (`melodico_scanner::tags`).
pub fn content_type(container: &str) -> &'static str {
    match container {
        "flac" => "audio/flac",
        "mp3" => "audio/mpeg",
        "mp4" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "aiff" => "audio/aiff",
        "wv" => "audio/x-wavpack",
        "ape" => "audio/x-ape",
        _ => "application/octet-stream",
    }
}

/// What to answer to a request of a file.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// 304: the client has this version (`If-None-Match`).
    NotModified,
    /// 200: the whole file.
    Whole,
    /// 206: the bytes from `start` to `end`, both included.
    Part { start: u64, end: u64 },
    /// 416: the range is outside the file, or not a range.
    Unsatisfiable,
}

/// An original file, open.
#[derive(Debug)]
pub struct Original {
    file: File,
    /// Its size in bytes.
    pub len: u64,
    /// A strong `ETag`, quoted: from the size and the time of the last change.
    pub etag: String,
    /// The time of the last change, as an HTTP date.
    pub last_modified: String,
}

impl Original {
    /// Opens the file at `path`.
    pub async fn open(path: &Path) -> io::Result<Original> {
        let file = File::open(path).await?;
        Self::from_file(file).await
    }

    /// Prepare a file already opened under its library root.
    pub async fn from_file(file: File) -> io::Result<Original> {
        let meta = file.metadata().await?;
        if !meta.is_file() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "not a file"));
        }
        let modified = meta.modified()?;
        let nanos = modified
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        Ok(Original {
            file,
            len: meta.len(),
            etag: format!("\"{:x}-{nanos:x}\"", meta.len()),
            last_modified: http_date(modified),
        })
    }

    /// The answer to a request with these headers. A range of another unit, several ranges, or an
    /// `If-Range` of another version give the whole file.
    pub fn answer(
        &self,
        range: Option<&str>,
        if_range: Option<&str>,
        if_none_match: Option<&str>,
    ) -> Answer {
        if if_none_match.is_some_and(|tags| self.matches(tags)) {
            return Answer::NotModified;
        }
        let current = if_range.is_none_or(|v| v == self.etag || v == self.last_modified);
        match range {
            Some(range) if current => self.range(range),
            _ => Answer::Whole,
        }
    }

    /// `If-None-Match`: `*` or a list of tags, weak or strong.
    fn matches(&self, tags: &str) -> bool {
        tags.split(',')
            .map(str::trim)
            .any(|t| t == "*" || t.strip_prefix("W/").unwrap_or(t) == self.etag)
    }

    /// The part a `Range` header asks for (RFC 9110, section 14.1.2).
    fn range(&self, header: &str) -> Answer {
        let header = header.trim();
        let Some(spec) = header
            .get(..6)
            .filter(|unit| unit.eq_ignore_ascii_case("bytes="))
            .map(|_| header[6..].trim())
        else {
            return Answer::Whole;
        };
        if spec.contains(',') {
            return Answer::Whole;
        }
        let part = spec.split_once('-').and_then(|(first, last)| {
            let (first, last) = (first.trim(), last.trim());
            let last_byte = self.len.checked_sub(1)?;
            if first.is_empty() {
                // The last `n` bytes.
                let n = number(last).filter(|&n| n > 0)?;
                return Some((self.len.saturating_sub(n), last_byte));
            }
            let start = number(first).filter(|&s| s <= last_byte)?;
            let end = if last.is_empty() {
                last_byte
            } else {
                number(last).filter(|&e| e >= start)?.min(last_byte)
            };
            Some((start, end))
        });
        match part {
            Some((start, end)) => Answer::Part { start, end },
            None => Answer::Unsatisfiable,
        }
    }

    /// The file from `start` (included), `len` bytes long.
    pub async fn read(mut self, start: u64, len: u64) -> io::Result<Take<File>> {
        self.file.seek(SeekFrom::Start(start)).await?;
        Ok(self.file.take(len))
    }
}

/// `modified` as an HTTP date. `httpdate` panics on a time before 1970 or from the year 10000 on,
/// which a file can have: such a time gives the start of 1970.
fn http_date(modified: SystemTime) -> String {
    const YEAR_10000: u64 = 253_402_300_800;
    let shown = match modified.duration_since(UNIX_EPOCH) {
        Ok(since) if since.as_secs() < YEAR_10000 => modified,
        _ => UNIX_EPOCH,
    };
    httpdate::fmt_http_date(shown)
}

/// Digits only: `u64::from_str` also takes a sign.
fn number(s: &str) -> Option<u64> {
    if s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests;

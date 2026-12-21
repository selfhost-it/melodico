//! Downloads of original files: the names they get on the disk of the client, and the
//! ZIP of an album, written as it is sent. See docs/streaming.md.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io;
use std::path::PathBuf;
use std::time::SystemTime;

use async_zip::base::write::ZipFileWriter;
use async_zip::{Compression, ZipDateTime, ZipDateTimeBuilder, ZipEntryBuilder};
use futures_util::AsyncWriteExt as _;
use tokio::fs::File;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt as _};

use crate::original::CHUNK;

/// The longest name, in bytes: file systems take 255, and a ZIP path holds two names.
const LONGEST: usize = 200;

/// `name` as a file name that Windows, macOS and Linux all take: no `<>:"/\|?*` or control
/// characters, no dot or space at the ends, not a device name of Windows (`CON`, `NUL`…), at most
/// [`LONGEST`] bytes and never empty.
pub fn clean(name: &str) -> String {
    let mapped: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let mut cut = mapped.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if cut.len() > LONGEST {
        let end = (0..=LONGEST).rev().find(|&i| cut.is_char_boundary(i));
        cut = cut[..end.unwrap_or(0)].trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    }
    let stem = cut.split('.').next().unwrap_or_default().trim_end();
    if cut.is_empty() || is_device(stem) {
        format!("_{cut}")
    } else {
        cut.to_owned()
    }
}

/// A device name of Windows: a file cannot have it, whatever its extension.
fn is_device(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit())
}

/// The name of the file of a track: `NN - Title.ext`, `D-NN - Title.ext` when `disc` is given (an
/// album of several discs), `Title.ext` without a number. `path` gives the extension.
pub fn track_name(disc: Option<i64>, number: Option<i64>, title: &str, path: &str) -> String {
    let prefix = match (disc, number) {
        (Some(disc), Some(n)) => format!("{disc}-{n:02} - "),
        (None, Some(n)) => format!("{n:02} - "),
        (_, None) => String::new(),
    };
    let name = clean(&format!("{prefix}{title}"));
    match std::path::Path::new(path).extension() {
        Some(ext) => format!("{name}.{}", clean(&ext.to_string_lossy())),
        None => name,
    }
}

/// `names`, each different from the others also for a file system that ignores case: a repeated
/// name gets ` (2)`, ` (3)`… before its extension.
pub fn unique(names: Vec<String>) -> Vec<String> {
    let mut taken = HashSet::new();
    names
        .into_iter()
        .map(|name| {
            let (stem, ext) = match name.rsplit_once('.') {
                Some((stem, ext)) if !stem.is_empty() => (stem.to_owned(), format!(".{ext}")),
                _ => (name.clone(), String::new()),
            };
            let mut candidate = name;
            let mut n = 1;
            while !taken.insert(candidate.to_lowercase()) {
                n += 1;
                candidate = format!("{stem} ({n}){ext}");
            }
            candidate
        })
        .collect()
}

/// The `Content-Disposition` of a file to save as `name`, a name from [`clean`]: ASCII in
/// `filename`, every character in `filename*` (RFC 6266).
pub fn attachment(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| if c.is_ascii() { c } else { '_' })
        .collect();
    let mut encoded = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            write!(encoded, "%{byte:02X}").expect("a String takes it");
        }
    }
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

/// A file of a ZIP.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its path in the ZIP, with `/`.
    pub name: String,
    /// The file on disk.
    pub path: PathBuf,
}

/// Writes the ZIP of `entries` to `out` as it reads them: stored, not compressed, zip64 so a file
/// or the whole can pass 4 GiB. Memory stays that of one chunk, whatever the size of the files. A
/// file gone from the disk is left out; any other error stops the ZIP.
pub async fn zip<W: AsyncWrite + Unpin>(entries: Vec<Entry>, out: W) -> io::Result<()> {
    zip_with(entries, out, File::open).await
}

/// Open one file at a time so callers can enforce their own directory and symlink rules.
pub async fn zip_with<W, F>(
    entries: Vec<Entry>,
    out: W,
    open: impl Fn(PathBuf) -> F,
) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
    F: Future<Output = io::Result<File>>,
{
    let mut zip = ZipFileWriter::with_tokio(out);
    let mut buffer = vec![0; CHUNK];
    for entry in entries {
        let mut file = match open(entry.path).await {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                tracing::warn!(name = %entry.name, "a file of the ZIP is gone: left out");
                continue;
            }
            Err(e) => return Err(e),
        };
        let mut header = ZipEntryBuilder::new(entry.name.into(), Compression::Stored)
            .unix_permissions(0o100_644);
        let modified = file.metadata().await.ok().and_then(|m| m.modified().ok());
        if let Some(date) = modified.and_then(zip_date) {
            header = header.last_modification_date(date);
        }
        let mut writer = zip
            .write_entry_stream(header)
            .await
            .map_err(io::Error::other)?;
        copy(&mut file, &mut writer, &mut buffer).await?;
        writer.close().await.map_err(io::Error::other)?;
    }
    let mut out = zip.close().await.map_err(io::Error::other)?.into_inner();
    out.shutdown().await
}

/// The modification time of a file as a ZIP holds it: local time, as `unzip` and the file managers
/// show it, to 2 seconds. None outside 1980 to 2107, which the format cannot hold.
fn zip_date(modified: SystemTime) -> Option<ZipDateTime> {
    let local = jiff::ZonedDateTime::try_from(modified).ok()?;
    if !(1980..=2107).contains(&local.year()) {
        return None;
    }
    let part = |n: i8| u32::from(n.unsigned_abs());
    let date = ZipDateTimeBuilder::new()
        .year(local.year().into())
        .month(part(local.month()))
        .day(part(local.day()))
        .hour(part(local.hour()))
        .minute(part(local.minute()))
        .second(part(local.second()));
    Some(date.build())
}

/// Copies `from` to `to` through `buffer`.
async fn copy<R, W>(from: &mut R, to: &mut W, buffer: &mut [u8]) -> io::Result<()>
where
    R: AsyncRead + Unpin,
    W: futures_util::AsyncWrite + Unpin,
{
    loop {
        let n = from.read(buffer).await?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&buffer[..n]).await?;
    }
}

#[cfg(test)]
mod tests;

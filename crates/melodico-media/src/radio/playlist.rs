//! Playlists that lead to a stream: PLS and M3U. An M3U8 of HLS is refused: melodico does not play
//! HLS in the MVP.

use url::Url;

use super::Error;

/// The largest playlist read.
pub(crate) const MAX_BYTES: usize = 64 << 10;

/// The types of PLS and M3U answers.
const TYPES: [&str; 7] = [
    "audio/x-scpls",
    "application/pls+xml",
    "audio/x-mpegurl",
    "audio/mpegurl",
    "application/x-mpegurl",
    "application/vnd.apple.mpegurl",
    "application/mpegurl",
];

/// True for an answer that is a playlist: its type says so, or, when its type is not audio, the
/// extension of its URL (`.pls`, `.m3u`, `.m3u8`). `kind` is the type without parameters, in lower
/// case.
pub(crate) fn is_playlist(url: &Url, kind: &str) -> bool {
    if TYPES.contains(&kind) {
        return true;
    }
    if kind.starts_with("audio/") || kind == "application/ogg" {
        return false;
    }
    let path = url.path().to_ascii_lowercase();
    [".pls", ".m3u", ".m3u8"].iter().any(|e| path.ends_with(e))
}

/// The first stream of the playlist `text`, which came from `base`; without a base, only absolute
/// URLs count.
pub(crate) fn first(base: Option<&Url>, text: &str) -> Result<Url, Error> {
    if text
        .lines()
        .any(|line| line.trim_start().starts_with("#EXT-X-"))
    {
        return Err(Error::Hls);
    }
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let entry = match line.split_once('=') {
            // PLS: `File1=http://…`; other keys (`Title1`, `Length1`, `NumberOfEntries`) are not
            // streams.
            Some((key, value)) if key.chars().all(|c| c.is_ascii_alphanumeric()) => {
                if !key.to_ascii_lowercase().starts_with("file") {
                    continue;
                }
                value.trim()
            }
            // M3U: a URL, maybe relative to the playlist.
            _ => line,
        };
        let url = match base {
            Some(base) => base.join(entry),
            None => Url::parse(entry),
        };
        if let Ok(url) = url
            && matches!(url.scheme(), "http" | "https")
        {
            return Ok(url);
        }
    }
    Err(Error::Failed("a playlist without a stream".to_owned()))
}

#[cfg(test)]
mod tests;

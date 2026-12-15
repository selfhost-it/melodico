//! What an album takes from its tracks: the most frequent values and the format, the
//! album artist.

use crate::credits::{norm, split};

/// The name of the special artist of albums without one artist, in English; its
/// normalized name is `various artists`.
pub const VARIOUS_ARTISTS: &str = "Various Artists";

/// The most frequent of `values`; the first seen on a tie.
pub fn most_frequent<T: PartialEq>(values: impl IntoIterator<Item = T>) -> Option<T> {
    let mut counts: Vec<(T, usize)> = Vec::new();
    for value in values {
        match counts.iter_mut().find(|(seen, _)| *seen == value) {
            Some((_, n)) => *n += 1,
            None => counts.push((value, 1)),
        }
    }
    let most = counts.iter().map(|(_, n)| *n).max()?;
    counts
        .into_iter()
        .find(|(_, n)| *n == most)
        .map(|(value, _)| value)
}

/// What a track says about the artist of its album.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Credit {
    /// The first `ALBUMARTIST` value, as written.
    pub album_artist: Option<String>,
    /// The id of the main artist.
    pub main: Option<i64>,
    pub compilation: bool,
}

/// The artist of an album.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlbumArtist {
    /// The name of the `ALBUMARTIST` tag.
    Tagged(String),
    /// The id of the main artist of most tracks.
    Main(i64),
    /// The special artist [`VARIOUS_ARTISTS`].
    Various,
}

/// The artist of an album of `tracks`:
/// 1. the `ALBUMARTIST` most tracks give (its main artist, split as `ARTIST` is);
/// 2. else, unless a track is flagged as part of a compilation, the most frequent main artist if
///    it has at least half of the tracks;
/// 3. else [`AlbumArtist::Various`].
pub fn album_artist(tracks: &[Credit]) -> AlbumArtist {
    let tagged: Vec<(String, String)> = tracks
        .iter()
        .filter_map(|t| split(t.album_artist.as_deref()?).into_iter().next())
        .map(|name| (norm(&name), name))
        .collect();
    if let Some(key) = most_frequent(tagged.iter().map(|(key, _)| key)) {
        let name = tagged.iter().find(|(k, _)| k == key).map(|(_, name)| name);
        return AlbumArtist::Tagged(name.cloned().unwrap_or_default());
    }
    if tracks.iter().any(|t| t.compilation) {
        return AlbumArtist::Various;
    }
    let Some(main) = most_frequent(tracks.iter().filter_map(|t| t.main)) else {
        return AlbumArtist::Various;
    };
    let count = tracks.iter().filter(|t| t.main == Some(main)).count();
    if 2 * count >= tracks.len() {
        AlbumArtist::Main(main)
    } else {
        AlbumArtist::Various
    }
}

/// The audio format of a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format<'a> {
    pub codec: &'a str,
    pub container: &'a str,
    pub bit_depth: Option<i64>,
    pub sample_rate: Option<i64>,
    /// kbit/s.
    pub bitrate: Option<i64>,
}

/// The format of an album whose tracks differ in codec, depth or rate.
pub const MIXED: &str = "mixed";

/// The format of an album: `FLAC 24/96` when every track has that codec, depth and rate; `MP3 320`
/// for lossy tracks of one codec, with their mean bitrate; `mixed` when the tracks differ, a code
/// that the web app shows in the language of the user.
pub fn format_summary(tracks: &[Format<'_>]) -> Option<String> {
    let first = tracks.first()?;
    let lossless = matches!(first.codec, "flac" | "alac" | "pcm" | "wavpack" | "ape");
    let same = tracks.iter().all(|t| {
        t.codec == first.codec
            && t.container == first.container
            && (!lossless || (t.bit_depth, t.sample_rate) == (first.bit_depth, first.sample_rate))
    });
    if !same {
        return Some(MIXED.to_owned());
    }
    let label = label(first);
    let quality = if lossless {
        first
            .bit_depth
            .zip(first.sample_rate)
            .map(|(depth, rate)| format!("{depth}/{}", khz(rate)))
    } else {
        let rates: Vec<i64> = tracks.iter().filter_map(|t| t.bitrate).collect();
        let count = i64::try_from(rates.len()).unwrap_or(i64::MAX);
        (count > 0).then(|| (rates.iter().sum::<i64>() / count).to_string())
    };
    Some(quality.map_or_else(|| label.to_owned(), |q| format!("{label} {q}")))
}

fn label(format: &Format<'_>) -> &'static str {
    match (format.codec, format.container) {
        ("flac", _) => "FLAC",
        ("alac", _) => "ALAC",
        ("aac", _) => "AAC",
        ("mp3", _) => "MP3",
        ("opus", _) => "Opus",
        ("vorbis", _) => "Vorbis",
        ("pcm", "aiff") => "AIFF",
        ("pcm", _) => "WAV",
        ("wavpack", _) => "WavPack",
        ("ape", _) => "APE",
        _ => "?",
    }
}

/// A sample rate in kHz: `44.1`, `96`.
fn khz(rate: i64) -> String {
    let (whole, part) = (rate / 1000, rate % 1000);
    if part == 0 {
        return whole.to_string();
    }
    let part = format!("{part:03}");
    format!("{whole}.{}", part.trim_end_matches('0'))
}

#[cfg(test)]
mod tests;

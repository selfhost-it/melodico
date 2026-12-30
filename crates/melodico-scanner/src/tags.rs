//! The tags and audio properties of a file, read with lofty, and symphonia when lofty gives no
//! duration.

mod fallback;
mod gain;
mod name;

use crate::issues::Category;
use std::fs::File;
use std::io::Seek;
use std::path::Path;

use lofty::ape::{ApeFile, ApeTag};
use lofty::config::ParseOptions;
use lofty::error::FileParseError;
use lofty::file::FileType;
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::Tag;
use lofty::wavpack::WavPackFile;
use serde::Serialize;

pub use fallback::probe;
pub use gain::ReplayGain;
pub use name::title_from_name;

/// The longest value of a tag kept, in bytes: a longer one is cut there, on a character.
const VALUE_MAX: usize = 1024;
/// The most values of one tag kept. Both bounds keep a crafted file from slowing the scan, which
/// splits these values into artists and genres.
const VALUES_MAX: usize = 64;

/// What the tags of a file say, trimmed, empty values left out, within [`VALUE_MAX`] and
/// [`VALUES_MAX`]. Saved as `tracks.file_tags`;
/// artists and genres are split later.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Tags {
    /// Index only the type of embedded lyrics, never the text itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedded_lyrics: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The values of `ARTISTS`, else those of `ARTIST`: the main artist first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub album_artists: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub barcode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isrc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc_total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    /// The date as written: `2021`, `2021-03-05`…
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub genres: Vec<String>,
    /// `TCMP`, `cpil` or `COMPILATION` set.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub compilation: bool,
    #[serde(skip_serializing_if = "MusicBrainz::is_empty")]
    pub musicbrainz: MusicBrainz,
    #[serde(skip_serializing_if = "ReplayGain::is_empty")]
    pub replay_gain: ReplayGain,
}

/// The `MusicBrainz` ids of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MusicBrainz {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_group: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub album_artists: Vec<String>,
}

impl MusicBrainz {
    pub fn is_empty(&self) -> bool {
        *self == MusicBrainz::default()
    }
}

/// The audio properties of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Audio {
    pub duration_ms: i64,
    /// kbit/s.
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    /// `flac`, `alac`, `aac`, `mp3`, `opus`, `vorbis`, `pcm`, `wavpack`, `ape`.
    pub codec: &'static str,
    /// `flac`, `mp4`, `mp3`, `aac`, `ogg`, `wav`, `aiff`, `wv`, `ape`.
    pub container: &'static str,
}

/// Whether the scanner's codec name denotes a lossless source.
pub fn is_lossless(codec: &str) -> bool {
    matches!(codec, "flac" | "alac" | "pcm" | "wavpack" | "ape")
}

impl Audio {
    pub fn is_lossless(&self) -> bool {
        is_lossless(self.codec)
    }

    /// Lossless, over 16 bits or 48 kHz.
    pub fn is_hires(&self) -> bool {
        self.is_lossless()
            && (self.bit_depth.is_some_and(|b| b > 16)
                || self.sample_rate.is_some_and(|r| r > 48_000))
    }
}

/// A file read.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub tags: Tags,
    pub audio: Audio,
    /// The title shown: the tag, else one from the file name.
    pub title: String,
}

/// Reads the tags and properties of `path`. A file without a duration is an error, and so is a
/// file that makes the readers panic: they parse files melodico did not write, and one malformed
/// file must fail alone, not the scan of the whole library.
pub fn read(path: &Path) -> Result<Read, String> {
    read_classified(path).map_err(|(_, message)| message)
}

/// Keep the error class until the scanner has recorded it. Raw errors stay in the log.
pub(crate) fn read_classified(path: &Path) -> Result<Read, (Category, String)> {
    guarded(|| Ok(read_file(path))).map_err(|message| (Category::Unknown, message))?
}

fn classify(error: &dyn std::error::Error) -> Category {
    let mut source = error.source();
    while let Some(cause) = source {
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            return io.kind().into();
        }
        source = cause.source();
    }
    Category::Format
}

/// The result of `work`, or an error when it panics.
pub(crate) fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err("a malformed file: its reader failed".to_owned()))
}

fn read_file(path: &Path) -> Result<Read, (Category, String)> {
    // Without the pictures: only the choice of a cover needs one, and reads it then.
    let file = Probe::open(path)
        .and_then(|probe| {
            // The extension alone identifies .ogg as Vorbis and leaves .oga unidentified.
            let probe = match probe.file_type() {
                Some(FileType::Vorbis) | None => probe.guess_file_type()?,
                _ => probe,
            };
            probe
                .options(ParseOptions::new().read_cover_art(false))
                .read()
        })
        .map_err(|e| (classify(&e), e.to_string()))?;
    let tag = file.primary_tag().or_else(|| file.first_tag());
    let mut tags = tag.map_or_default(normalize);
    let mut audio = audio(file.file_type(), file.properties());
    if audio.duration_ms <= 0 || audio.sample_rate.is_none() || audio.channels.is_none() {
        match probe(path) {
            Ok(found) => found.fill(&mut audio),
            Err(e) => tracing::debug!(path = %path.display(), error = %e, "symphonia"),
        }
    }
    if audio.duration_ms <= 0 {
        return Err((Category::Format, "no duration".to_owned()));
    }
    tags.embedded_lyrics = crate::lyrics::from_tags(file).first().map(|line| {
        if line.start.is_some() {
            "synced"
        } else {
            "plain"
        }
    });
    let title = tags.title.clone().unwrap_or_else(|| title_from_name(path));
    Ok(Read { tags, audio, title })
}

fn normalize(tag: &Tag) -> Tags {
    let text = |key| {
        tag.get_strings(key)
            .map(str::trim)
            .find(|v| !v.is_empty())
            .map(bounded)
    };
    let texts = |key| -> Vec<String> {
        tag.get_strings(key)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .take(VALUES_MAX)
            .map(bounded)
            .collect()
    };
    let mut artists = texts(ItemKey::TrackArtists);
    if artists.is_empty() {
        artists = texts(ItemKey::TrackArtist);
    }
    let number = |key, total| numbers(text(key).as_deref(), text(total).as_deref());
    let (track, track_total) = number(ItemKey::TrackNumber, ItemKey::TrackTotal);
    let (disc, disc_total) = number(ItemKey::DiscNumber, ItemKey::DiscTotal);
    let date = text(ItemKey::RecordingDate)
        .or_else(|| text(ItemKey::Year))
        .or_else(|| text(ItemKey::ReleaseDate))
        .or_else(|| text(ItemKey::OriginalReleaseDate));
    let compilation =
        text(ItemKey::FlagCompilation).is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    Tags {
        embedded_lyrics: None,
        title: text(ItemKey::TrackTitle),
        artists,
        album_artists: texts(ItemKey::AlbumArtist),
        album: text(ItemKey::AlbumTitle),
        label: text(ItemKey::Label).or_else(|| text(ItemKey::Publisher)),
        barcode: text(ItemKey::Barcode),
        isrc: text(ItemKey::Isrc),
        track,
        track_total,
        disc,
        disc_total,
        year: date.as_deref().and_then(year),
        date,
        genres: texts(ItemKey::Genre),
        compilation,
        replay_gain: gain::read(text),
        musicbrainz: MusicBrainz {
            recording: text(ItemKey::MusicBrainzRecordingId),
            track: text(ItemKey::MusicBrainzTrackId),
            release: text(ItemKey::MusicBrainzReleaseId),
            release_group: text(ItemKey::MusicBrainzReleaseGroupId),
            artists: texts(ItemKey::MusicBrainzArtistId),
            album_artists: texts(ItemKey::MusicBrainzReleaseArtistId),
        },
    }
}

/// `value` cut to [`VALUE_MAX`] bytes, on a character, and trimmed again.
fn bounded(value: &str) -> String {
    let mut end = value.len().min(VALUE_MAX);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].trim_end().to_owned()
}

/// A number and its total: `"3"` and `"12"`, or `"3/12"` alone. Zero is no number.
pub fn numbers(number: Option<&str>, total: Option<&str>) -> (Option<u32>, Option<u32>) {
    let parse = |v: &str| v.trim().parse::<u32>().ok().filter(|n| *n > 0);
    let (number, of) = match number.map(|v| v.split_once('/')) {
        Some(Some((n, of))) => (parse(n), parse(of)),
        Some(None) => (number.and_then(parse), None),
        None => (None, None),
    };
    (number, total.and_then(parse).or(of))
}

/// The year of a date such as `2021`, `2021-03-05` or `2021-03-05T10:00:00`.
pub fn year(date: &str) -> Option<i32> {
    let digits = date.trim().get(..4)?;
    digits
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| digits.parse().ok())
        .flatten()
        .filter(|y| *y > 0)
}

/// The APE tag of an APE or `WavPack` file, read again: lofty's generic tag leaves out its pictures.
pub(crate) fn ape_tag(
    file: &mut File,
    file_type: FileType,
) -> Result<Option<ApeTag>, FileParseError> {
    Ok(match file_type {
        FileType::Ape => {
            file.rewind()?;
            ApeFile::read_from(file, ParseOptions::new())?.remove_ape()
        }
        FileType::WavPack => {
            file.rewind()?;
            WavPackFile::read_from(file, ParseOptions::new())?.remove_ape()
        }
        _ => None,
    })
}

fn audio(file_type: FileType, p: &lofty::properties::FileProperties) -> Audio {
    let (codec, container) = match file_type {
        FileType::Flac => ("flac", "flac"),
        // ALAC (and FLAC in MP4) gives a bit depth; AAC does not.
        FileType::Mp4 if p.bit_depth().is_some() => ("alac", "mp4"),
        FileType::Mp4 => ("aac", "mp4"),
        FileType::Aac => ("aac", "aac"),
        FileType::Mpeg => ("mp3", "mp3"),
        FileType::Opus => ("opus", "ogg"),
        FileType::Vorbis => ("vorbis", "ogg"),
        FileType::Wav => ("pcm", "wav"),
        FileType::Aiff => ("pcm", "aiff"),
        FileType::WavPack => ("wavpack", "wv"),
        FileType::Ape => ("ape", "ape"),
        _ => ("unknown", "unknown"),
    };
    Audio {
        duration_ms: i64::try_from(p.duration().as_millis()).unwrap_or(i64::MAX),
        bitrate: p.audio_bitrate().or(p.overall_bitrate()).filter(|b| *b > 0),
        sample_rate: p.sample_rate().filter(|r| *r > 0),
        bit_depth: p.bit_depth().filter(|b| *b > 0),
        channels: p.channels().filter(|c| *c > 0),
        codec,
        container,
    }
}

#[cfg(test)]
mod tests;

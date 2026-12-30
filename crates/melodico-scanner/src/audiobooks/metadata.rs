use std::cmp::Ordering;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::{fingerprint, tags};

use super::chapters::{self, Chapter};

#[derive(Default, serde::Deserialize, serde::Serialize)]
pub(super) struct File {
    pub path: String,
    pub fingerprint: String,
    pub duration_ms: i64,
    pub codec: Option<String>,
    pub container: String,
    pub bitrate: Option<u32>,
    pub disc: u32,
    pub track: u32,
    pub zero: bool,
    pub chapters: Vec<Chapter>,
    #[serde(skip)]
    pub analysis: Option<String>,
}

impl File {
    pub fn read(root: &Path, path: String, ffprobe: &Path) -> Result<(Self, Metadata), String> {
        let absolute = root.join(&path);
        let fingerprint = fingerprint::fingerprint(&absolute).map_err(|e| e.to_string())?;
        let read = tags::read(&absolute)?;
        let mut probe = Command::new(ffprobe);
        probe.args([
            "-v",
            "error",
            "-show_format",
            "-show_chapters",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "json",
        ]);
        if absolute
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("m4a") || ext.eq_ignore_ascii_case("m4b"))
        {
            probe.args(["-export_all", "1"]);
        }
        let output = probe
            .arg("-i")
            .arg(&absolute)
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err("ffprobe could not read the file".to_owned());
        }
        let extra = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
        drop(output);
        let source = Source { read, extra };
        let meta = book(&source, crate::write::dir_of(&path));
        let duration_ms = source.read.audio.duration_ms;
        let file = Self {
            analysis: None,
            zero: source.chapter_zero(&path),
            container: source.container(&path).into(),
            codec: source.codec().map(str::to_owned),
            disc: source.read.tags.disc.unwrap_or(1),
            track: source.read.tags.track.unwrap_or(u32::MAX),
            bitrate: source.read.audio.bitrate,
            chapters: chapters::parse(&source.extra, duration_ms, source.read.tags.title),
            duration_ms,
            path,
            fingerprint,
        };
        Ok((file, meta))
    }

    pub fn order(&self, other: &Self) -> Ordering {
        self.disc
            .cmp(&other.disc)
            .then_with(|| other.zero.cmp(&self.zero))
            .then_with(|| self.track.cmp(&other.track))
            .then_with(|| natural_order(self.name(), other.name()))
            .then_with(|| self.path.cmp(&other.path))
    }

    fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn format(&self) -> String {
        let container = self.container.to_uppercase();
        let codec = self.codec.as_deref().unwrap_or_default().to_uppercase();
        let mut label = if container == codec || codec.is_empty() {
            container
        } else {
            format!("{container} · {codec}")
        };
        if let Some(rate) = self.bitrate {
            write!(label, " {rate} kbps").expect("writing to a string cannot fail");
        }
        label
    }
}

/// Only alive while extracting one file.
struct Source {
    read: tags::Read,
    extra: Value,
}

impl Source {
    fn chapter_zero(&self, path: &str) -> bool {
        let tag_number = self
            .tag(&["track", "tracknumber"])
            .and_then(|tag| tag.split('/').next())
            .and_then(|tag| tag.trim().parse::<u32>().ok());
        self.read.tags.track.or(tag_number) == Some(0)
            || Path::new(path)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| {
                    stem.split(|c: char| !c.is_ascii_digit())
                        .any(|part| part == "00")
                })
    }

    fn tag(&self, keys: &[&str]) -> Option<&str> {
        let tags = self.extra["format"]["tags"].as_object()?;
        keys.iter().find_map(|key| {
            tags.iter().find_map(|(name, value)| {
                name.eq_ignore_ascii_case(key)
                    .then(|| value.as_str().map(str::trim).filter(|v| !v.is_empty()))
                    .flatten()
            })
        })
    }

    fn container(&self, path: &str) -> &'static str {
        if path.to_ascii_lowercase().ends_with(".m4b") {
            "M4B"
        } else if path.to_ascii_lowercase().ends_with(".m4a") {
            "M4A"
        } else if self.read.audio.container == "mp3" {
            "MP3"
        } else {
            self.read.audio.container
        }
    }

    /// MP4 can carry AAC, ALAC or FLAC. Prefer the actual audio stream over bit-depth hints.
    fn codec(&self) -> Option<&str> {
        let codec = self.extra["streams"][0]["codec_name"]
            .as_str()
            .filter(|name| !name.is_empty() && *name != "unknown")
            .unwrap_or(self.read.audio.codec);
        match codec {
            "unknown" | "" => None,
            name if name.starts_with("pcm_") => Some("pcm"),
            name => Some(name),
        }
    }
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
pub(super) struct Metadata {
    pub title: String,
    pub authors: Vec<String>,
    pub narrators: Vec<String>,
    pub series: Option<String>,
    #[serde(with = "series_bits")]
    pub series_index: Option<f64>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub genres: Vec<String>,
    pub isbn: Option<String>,
    pub publisher: Option<String>,
    pub language: Option<String>,
    pub description: Option<String>,
}

fn book(first: &Source, folder: &str) -> Metadata {
    let tags = &first.read.tags;
    let folder_name = folder.rsplit('/').next().unwrap_or(folder);
    let (folder_name, folder_narrator) = folder_name
        .strip_suffix(']')
        .and_then(|name| name.rsplit_once(" [read by "))
        .map_or((folder_name, None), |(name, narrator)| {
            (name, Some(narrator))
        });
    let (folder_series, folder_index) = series_from_folder(folder_name);
    let authors = if !tags.album_artists.is_empty() {
        tags.album_artists.clone()
    } else if let Some(author) = first.tag(&["album_artist", "albumartist"]) {
        vec![author.to_owned()]
    } else if !tags.artists.is_empty() {
        tags.artists.clone()
    } else {
        first
            .tag(&["author"])
            .map(str::to_owned)
            .into_iter()
            .collect()
    };
    Metadata {
        title: tags
            .album
            .clone()
            .or_else(|| first.tag(&["album"]).map(str::to_owned))
            .unwrap_or_else(|| {
                if folder_name.is_empty() {
                    first.read.title.clone()
                } else {
                    folder_name.to_owned()
                }
            }),
        authors,
        narrators: first
            .tag(&["narrator", "©nrt", "[169]nrt", "composer"])
            .or(folder_narrator)
            .map(str::to_owned)
            .into_iter()
            .collect(),
        series: first
            .tag(&["series", "©mvn", "[169]mvn", "movement"])
            .or(folder_series)
            .map(str::to_owned),
        series_index: first
            .tag(&[
                "series-part",
                "series_part",
                "©mvi",
                "[169]mvi",
                "movement_index",
            ])
            .and_then(number)
            .or(folder_index),
        year: tags.year,
        genre: tags.genres.first().cloned(),
        genres: tags.genres.clone(),
        isbn: first
            .tag(&["isbn", "isbn-13", "isbn-10"])
            .map(str::to_owned),
        publisher: first.tag(&["publisher", "organization"]).map(str::to_owned),
        language: first.tag(&["language"]).map(str::to_owned),
        description: first
            .tag(&["description", "synopsis", "comment"])
            .map(str::to_owned),
    }
}

fn number(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0)
}

fn series_from_folder(folder: &str) -> (Option<&str>, Option<f64>) {
    let candidate = folder.split_once(" - ").map_or(folder, |(left, _)| left);
    match candidate.rsplit_once(' ') {
        Some((name, suffix)) if let Some(index) = number(suffix) => (Some(name), Some(index)),
        _ => (None, None),
    }
}

fn natural_order(left: &str, right: &str) -> Ordering {
    let left = left.to_lowercase();
    let right = right.to_lowercase();
    let (mut a, mut b) = (left.as_bytes(), right.as_bytes());
    while let (Some(x), Some(y)) = (a.first(), b.first()) {
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let ai = a.iter().take_while(|byte| byte.is_ascii_digit()).count();
            let bi = b.iter().take_while(|byte| byte.is_ascii_digit()).count();
            let significant = |digits: &[u8]| digits.iter().take_while(|d| **d == b'0').count();
            let sa = &a[significant(&a[..ai])..ai];
            let sb = &b[significant(&b[..bi])..bi];
            let order = sa.len().cmp(&sb.len()).then_with(|| sa.cmp(sb));
            if order != Ordering::Equal {
                return order;
            }
            a = &a[ai..];
            b = &b[bi..];
        } else {
            let order = x.cmp(y);
            if order != Ordering::Equal {
                return order;
            }
            a = &a[1..];
            b = &b[1..];
        }
    }
    a.len().cmp(&b.len())
}

// The JSON number parser may round a cached series index by one bit, making
// an unchanged book look edited. Preserve its exact SQLite REAL value.
mod series_bits {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[expect(clippy::ref_option, reason = "serde passes each field by reference")]
    pub fn serialize<S: Serializer>(index: &Option<f64>, serializer: S) -> Result<S::Ok, S::Error> {
        index.map(f64::to_bits).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<f64>, D::Error> {
        Ok(Option::<u64>::deserialize(deserializer)?.map(f64::from_bits))
    }
}

//! The scenario catalog of the `edge` library: which files to write, and what melodico must
//! make of them. The catalog lives in `catalog/*.toml`; each scenario documents its expected outcome,
//! which the library tests verify.

use std::io;

use serde::Deserialize;

/// The catalog files, embedded at build time.
const FILES: &[(&str, &str)] = &[
    ("albums.toml", include_str!("../catalog/albums.toml")),
    ("names.toml", include_str!("../catalog/names.toml")),
    ("files.toml", include_str!("../catalog/files.toml")),
];

/// Every scenario of the catalog, in file order.
pub fn scenarios() -> io::Result<Vec<Scenario>> {
    let mut all = Vec::new();
    for (name, text) in FILES {
        let file: CatalogFile = toml::from_str(text).map_err(|e| {
            io::Error::new(io::ErrorKind::InvalidData, format!("catalog/{name}: {e}"))
        })?;
        all.extend(file.scenario);
    }
    Ok(all)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFile {
    scenario: Vec<Scenario>,
}

/// A group of files under one folder, and what the scan must make of them.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// Unique, kebab-case.
    pub name: String,
    /// What the scenario covers, and which rule gives the expected outcome.
    pub about: String,
    /// Folder of the scenario, relative to the library root (`""` is the root).
    pub dir: String,
    /// Tags of every track; a track's own tags win.
    #[serde(default)]
    pub tags: Tags,
    #[serde(default)]
    pub tracks: Vec<Track>,
    /// Files that are not encoded audio: images, junk, links.
    #[serde(default)]
    pub extras: Vec<Extra>,
    pub expect: Expect,
}

/// An encoded audio file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    /// Path relative to the scenario folder.
    pub file: String,
    /// A `format::FORMATS` name; by default the first format with the file's extension.
    pub format: Option<String>,
    #[serde(default)]
    pub tags: Tags,
    #[serde(default)]
    pub expect: TrackExpect,
}

/// The tags written into a file; a missing field is not written. A file without any is untagged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    /// Multi-value `ARTISTS`.
    pub artists: Option<Vec<String>>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track: Option<u32>,
    pub track_total: Option<u32>,
    pub disc: Option<u32>,
    pub disc_total: Option<u32>,
    pub year: Option<u32>,
    /// One genre tag, written as is: separators included.
    pub genre: Option<String>,
    pub compilation: Option<bool>,
    /// Track gain written verbatim, including the unit (e.g. `"-6.50 dB"`).
    pub replaygain_track_gain: Option<String>,
    /// Linear track peak written verbatim (e.g. `"0.950000"`).
    pub replaygain_track_peak: Option<String>,
    /// Album gain written verbatim, including the unit (e.g. `"-5.20 dB"`).
    pub replaygain_album_gain: Option<String>,
    /// Linear album peak written verbatim (e.g. `"0.990000"`).
    pub replaygain_album_peak: Option<String>,
    /// R128 track gain written verbatim as signed Q7.8 integer text (e.g. `"-1536"`).
    /// Only Vorbis comments support R128. MP3 and M4A fail with `cannot hold R128TrackGain`.
    pub r128_track_gain: Option<String>,
    /// R128 album gain written verbatim as signed Q7.8 integer text. Vorbis comments only.
    pub r128_album_gain: Option<String>,
    /// Embedded front cover: a JPEG of this colour (`#rrggbb`).
    pub cover: Option<String>,
}

impl Tags {
    /// These tags, with the missing fields taken from `base`.
    #[must_use]
    pub fn over(&self, base: &Tags) -> Tags {
        Tags {
            title: self.title.clone().or_else(|| base.title.clone()),
            artist: self.artist.clone().or_else(|| base.artist.clone()),
            artists: self.artists.clone().or_else(|| base.artists.clone()),
            album: self.album.clone().or_else(|| base.album.clone()),
            album_artist: self
                .album_artist
                .clone()
                .or_else(|| base.album_artist.clone()),
            track: self.track.or(base.track),
            track_total: self.track_total.or(base.track_total),
            disc: self.disc.or(base.disc),
            disc_total: self.disc_total.or(base.disc_total),
            year: self.year.or(base.year),
            genre: self.genre.clone().or_else(|| base.genre.clone()),
            compilation: self.compilation.or(base.compilation),
            replaygain_track_gain: self
                .replaygain_track_gain
                .clone()
                .or_else(|| base.replaygain_track_gain.clone()),
            replaygain_track_peak: self
                .replaygain_track_peak
                .clone()
                .or_else(|| base.replaygain_track_peak.clone()),
            replaygain_album_gain: self
                .replaygain_album_gain
                .clone()
                .or_else(|| base.replaygain_album_gain.clone()),
            replaygain_album_peak: self
                .replaygain_album_peak
                .clone()
                .or_else(|| base.replaygain_album_peak.clone()),
            r128_track_gain: self
                .r128_track_gain
                .clone()
                .or_else(|| base.r128_track_gain.clone()),
            r128_album_gain: self
                .r128_album_gain
                .clone()
                .or_else(|| base.r128_album_gain.clone()),
            cover: self.cover.clone().or_else(|| base.cover.clone()),
        }
    }
}

/// A file that is not encoded audio.
#[derive(Debug, Clone, Deserialize)]
pub struct Extra {
    /// Path relative to the scenario folder.
    pub path: String,
    #[serde(flatten)]
    pub content: Content,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Content {
    /// A square image of this colour (`#rrggbb`); the extension picks jpg, png or webp.
    Image { image: String },
    /// A file holding this text: junk, a fake or empty audio file.
    Text { text: String },
    /// A symbolic link to this target, relative to the link's folder.
    Link { link: String },
}

/// The outcome of a scenario. The library tests check every field given; a missing field is not checked.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    /// The albums the scenario produces, all of them.
    #[serde(default)]
    pub albums: Vec<AlbumExpect>,
    /// Paths, relative to the scenario folder, that give no track and no album.
    #[serde(default)]
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlbumExpect {
    /// Album folder, relative to the scenario folder (`""` is the scenario folder).
    #[serde(default)]
    pub dir: String,
    pub title: String,
    /// The album artist.
    pub artist: Option<String>,
    /// The album goes to the special artist "Artisti vari" / "Various artists".
    #[serde(default)]
    pub various: bool,
    pub tracks: usize,
    pub discs: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    /// `"none"`, `"embedded"`, or the file name of the folder image.
    pub cover: Option<String>,
    pub format_summary: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackExpect {
    /// The title shown.
    pub title: Option<String>,
    /// Every artist of the track, the main one first.
    pub artists: Option<Vec<String>>,
    /// The guests among `artists`.
    pub featured: Option<Vec<String>>,
    /// Every genre, the main one first, with the spelling shown.
    pub genres: Option<Vec<String>>,
    pub disc: Option<u32>,
}

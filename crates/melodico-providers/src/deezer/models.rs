//! The answers of the Deezer API that melodico reads. Only the fields melodico uses: Deezer sends more.

use serde::{Deserialize, Deserializer};

/// A list: `{"data": [...], "total": n}`.
#[derive(Deserialize)]
pub(super) struct Page<T> {
    pub(super) data: Vec<T>,
    #[serde(default)]
    pub(super) total: usize,
}

/// The items of a list, for a field that holds one (`genres`).
fn data<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Page::deserialize(d)?.data)
}

/// An album found by `/search/album`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AlbumSummary {
    pub id: u64,
    pub title: String,
    pub artist: ArtistRef,
    pub cover_xl: Option<String>,
    pub nb_tracks: u32,
}

/// `/album/{id}`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Album {
    pub id: u64,
    pub title: String,
    /// `YYYY-MM-DD`.
    pub release_date: Option<String>,
    pub label: Option<String>,
    /// `album`, `ep`, `single` or `compile`.
    pub record_type: Option<String>,
    #[serde(default, deserialize_with = "data")]
    pub genres: Vec<Genre>,
    /// The main artists (`role` "Main") and the guests ("Featured").
    #[serde(default)]
    pub contributors: Vec<Contributor>,
    pub artist: ArtistRef,
    pub cover_xl: Option<String>,
    pub nb_tracks: u32,
}

/// A track of `/album/{id}/tracks`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Track {
    pub id: u64,
    /// The title with its version: "Instant Crush (feat. Julian Casablancas)".
    pub title: String,
    /// The title alone: "Instant Crush".
    #[serde(default)]
    pub title_short: String,
    /// The version alone, or empty: "(feat. Julian Casablancas)".
    #[serde(default)]
    pub title_version: String,
    /// Seconds.
    pub duration: u32,
    pub track_position: u32,
    pub disk_number: u32,
    pub isrc: Option<String>,
    pub artist: ArtistRef,
    /// Only some answers have them.
    #[serde(default)]
    pub contributors: Vec<Contributor>,
}

/// `/artist/{id}`, or an artist found by `/search/artist`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Artist {
    pub id: u64,
    pub name: String,
    pub picture_xl: Option<String>,
    /// The albums of the artist on Deezer.
    #[serde(default)]
    pub nb_album: u32,
}

/// The artist of an album or a track.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ArtistRef {
    pub id: u64,
    pub name: String,
}

/// An artist of an album or a track, with their role: "Main" or "Featured".
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Contributor {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub role: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Genre {
    pub id: i64,
    pub name: String,
}

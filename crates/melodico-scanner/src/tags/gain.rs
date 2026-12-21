//! `ReplayGain` values as stored in the file tags. Each value can be missing or malformed.

use lofty::prelude::ItemKey;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct ReplayGain {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_gain: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_peak: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_gain: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_peak: Option<f64>,
}

impl ReplayGain {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

pub(super) fn read(text: impl Fn(ItemKey) -> Option<String>) -> ReplayGain {
    let level = |key, fallback| {
        text(key)
            .as_deref()
            .and_then(gain)
            .or_else(|| text(fallback).as_deref().and_then(r128))
    };
    ReplayGain {
        track_gain: level(ItemKey::ReplayGainTrackGain, ItemKey::R128TrackGain),
        track_peak: text(ItemKey::ReplayGainTrackPeak).as_deref().and_then(peak),
        album_gain: level(ItemKey::ReplayGainAlbumGain, ItemKey::R128AlbumGain),
        album_peak: text(ItemKey::ReplayGainAlbumPeak).as_deref().and_then(peak),
    }
}

fn decibels(value: f64) -> Option<f64> {
    (-60.0..=60.0).contains(&value).then_some(value)
}

fn gain(text: &str) -> Option<f64> {
    let text = text.trim().to_ascii_lowercase();
    let number = text.strip_suffix("db").unwrap_or(&text).trim_end();
    decibels(number.replace(',', ".").parse().ok()?)
}

fn peak(text: &str) -> Option<f64> {
    let value = text.trim().parse::<f64>().ok()?;
    (value > 0.0 && value <= 10.0).then_some(value)
}

fn r128(text: &str) -> Option<f64> {
    // Signed Q7.8, relative to -23 LUFS. ReplayGain uses -18 LUFS.
    let value = text.trim().parse::<i16>().ok()?;
    decibels(f64::from(value) / 256.0 + 5.0)
}

#[cfg(test)]
mod tests;

//! Audio properties from symphonia, for the files lofty gives no duration, sample rate or channels.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::CodecParameters;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

use super::Audio;

/// What symphonia finds in the container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Probed {
    pub duration_ms: Option<i64>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    pub bit_depth: Option<u8>,
}

impl Probed {
    /// Fills in what `audio` lacks.
    pub fn fill(self, audio: &mut Audio) {
        if audio.duration_ms <= 0 {
            audio.duration_ms = self.duration_ms.unwrap_or_default();
        }
        audio.sample_rate = audio.sample_rate.or(self.sample_rate);
        audio.channels = audio.channels.or(self.channels);
        audio.bit_depth = audio.bit_depth.or(self.bit_depth);
    }
}

/// Reads the container of `path` with symphonia: FLAC, MP3, AAC, MP4, Ogg, WAV and AIFF.
pub fn probe(path: &Path) -> Result<Probed, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let stream = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let reader = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;
    let track = reader
        .default_track(TrackType::Audio)
        .ok_or("no audio track")?;
    let duration_ms = track
        .time_base
        .zip(track.duration)
        .and_then(|(base, duration)| base.calc_duration(duration))
        .and_then(|time| i64::try_from(time.as_millis()).ok());
    let mut probed = Probed {
        duration_ms,
        ..Probed::default()
    };
    if let Some(CodecParameters::Audio(params)) = &track.codec_params {
        probed.sample_rate = params.sample_rate;
        probed.channels = params
            .channels
            .as_ref()
            .and_then(|c| u8::try_from(c.count()).ok());
        probed.bit_depth = params.bits_per_sample.and_then(|b| u8::try_from(b).ok());
    }
    Ok(probed)
}

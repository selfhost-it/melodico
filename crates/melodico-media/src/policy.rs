//! The quality policy: one function decides whether a track plays as its original file or
//! in which transcode profile, from the maximum quality of the user and what the client asks for and
//! supports. The client can only lower the quality, never raise it. See docs/streaming.md.

use melodico_core::access::Quality;

use crate::transcode::{Container, Profile};

/// The audio of a track, as the scan read it.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// As the scan names it: `flac`, `mp3`, `opus`…
    pub codec: &'a str,
    pub lossless: bool,
    /// Kilobits per second, when the scan knows it.
    pub bitrate: Option<i64>,
}

/// A format a client asks for: Subsonic `format`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// The original file, untouched.
    Raw,
    Mp3,
    Opus,
}

/// What the client asks for and supports. The default asks for nothing and does not play Opus.
#[derive(Clone, Copy, Debug, Default)]
pub struct Request {
    /// The `quality` of the web player; `None` for `auto`.
    pub quality: Option<Quality>,
    /// Subsonic `maxBitRate`, in kbit/s; `None` or 0 for no limit.
    pub max_bitrate: Option<i64>,
    /// Subsonic `format`.
    pub format: Option<Format>,
    /// The container of Opus the client plays; `None` when it does not play Opus.
    pub opus: Option<Container>,
    /// The client cannot decode the format of the source (the web player asks `canPlayType`): it
    /// gets a transcode whenever there is ffmpeg.
    pub undecodable: bool,
}

/// What the client gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Original,
    Transcode(Profile),
}

impl Stream {
    /// `original`, or the name of the profile: the header `X-Melodico-Stream`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Stream::Original => "original",
            Stream::Transcode(profile) => profile.name(),
        }
    }
}

/// Why a track cannot play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `format=raw` from a user whose maximum quality is not `original`.
    RawNeedsOriginal,
    /// The maximum quality of the user does not allow the original, and ffmpeg is missing.
    NoTranscoding,
}

/// What `source` plays as for a user of maximum quality `user_max` whose client sends `request`;
/// `transcoding` is false without ffmpeg. The table of every case is in docs/streaming.md.
///
/// # Errors
/// [`Refusal::RawNeedsOriginal`] and [`Refusal::NoTranscoding`].
pub fn decide(
    source: Source,
    user_max: Quality,
    request: Request,
    transcoding: bool,
) -> Result<Stream, Refusal> {
    if request.format == Some(Format::Raw) {
        return match user_max {
            Quality::Original => Ok(Stream::Original),
            _ => Err(Refusal::RawNeedsOriginal),
        };
    }
    let client = request.max_bitrate.filter(|kbps| *kbps > 0);
    let limit = [kbps(user_max), request.quality.and_then(kbps), client]
        .into_iter()
        .flatten()
        .min();
    // A lossless file, or a lossy one of unknown bit rate, fits no limit.
    let lossy = source.bitrate.filter(|_| !source.lossless);
    let fits =
        |limit: Option<i64>| limit.is_none_or(|limit| lossy.is_some_and(|rate| rate <= limit));
    let same_format = match request.format {
        Some(Format::Mp3) => source.codec == "mp3",
        Some(Format::Opus) => source.codec == "opus",
        Some(Format::Raw) | None => true,
    };
    if fits(limit) && same_format && !request.undecodable {
        return Ok(Stream::Original);
    }
    // 320 only when neither the limit nor a lossy source is below it: never raise the quality.
    let high = limit.into_iter().chain(lossy).all(|kbps| kbps >= 320);
    let profile = match (request.format, request.opus) {
        (Some(Format::Opus), opus) => Profile::Opus128(opus.unwrap_or(Container::Ogg)),
        _ if high => Profile::Mp3_320,
        (Some(Format::Mp3), _) | (_, None) => Profile::Mp3_128,
        (_, Some(container)) => Profile::Opus128(container),
    };
    // Without ffmpeg the original plays when the user's maximum alone allows it.
    if transcoding {
        Ok(Stream::Transcode(profile))
    } else if fits(kbps(user_max)) {
        Ok(Stream::Original)
    } else {
        Err(Refusal::NoTranscoding)
    }
}

/// The name of the format of a file as the scan reads it (`codec`, `container`), as the web player
/// lists those it cannot decode: `flac`, `alac`, `aac`, `mp3`, `opus`, `vorbis`, `wav`, `aiff`,
/// `wavpack`, `ape`. PCM is named by its container.
#[must_use]
pub fn format<'a>(codec: &'a str, container: &'a str) -> &'a str {
    if codec == "pcm" { container } else { codec }
}

/// The bit rate of `quality`, in kbit/s: none for the original.
fn kbps(quality: Quality) -> Option<i64> {
    match quality {
        Quality::Original => None,
        Quality::Kbps320 => Some(320),
        Quality::Kbps128 => Some(128),
    }
}

#[cfg(test)]
mod tests;

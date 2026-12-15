use melodico_core::access::Quality::{self, Kbps128, Kbps320, Original};

use super::Stream::Transcode;
use super::{Format, Refusal, Request, Source, Stream, decide, format};
use crate::transcode::Container::{Ogg, Webm};
use crate::transcode::Profile::{Mp3_128, Mp3_320, Opus128};

const FLAC: Source = lossless("flac", 900);
const MP3_320: Source = lossy("mp3", Some(320));
const MP3_256: Source = lossy("mp3", Some(256));
const MP3_128: Source = lossy("mp3", Some(128));
const AAC_256: Source = lossy("aac", Some(256));
const AAC_96: Source = lossy("aac", Some(96));
const OPUS_96: Source = lossy("opus", Some(96));
const VORBIS: Source = lossy("vorbis", None);
const ALAC: Source = lossless("alac", 1000);

const fn lossless(codec: &'static str, kbps: i64) -> Source<'static> {
    Source {
        codec,
        lossless: true,
        bitrate: Some(kbps),
    }
}

const fn lossy(codec: &'static str, bitrate: Option<i64>) -> Source<'static> {
    Source {
        codec,
        lossless: false,
        bitrate,
    }
}

/// Nothing asked, no Opus.
const NONE: Request = Request {
    quality: None,
    max_bitrate: None,
    format: None,
    opus: None,
    undecodable: false,
};

/// The web player: its `quality` and its `opus`.
const fn web(quality: Option<Quality>, opus: Option<crate::transcode::Container>) -> Request {
    Request {
        quality,
        opus,
        ..NONE
    }
}

/// A Subsonic app: `maxBitRate` and `format`.
const fn app(max_bitrate: Option<i64>, format: Option<Format>) -> Request {
    Request {
        max_bitrate,
        format,
        ..NONE
    }
}

const ORIGINAL: Result<Stream, Refusal> = Ok(Stream::Original);

/// The source, the maximum quality of the user, the request, ffmpeg present, what plays.
type Case = (
    Source<'static>,
    Quality,
    Request,
    bool,
    Result<Stream, Refusal>,
);

/// Every case of the table in docs/streaming.md, in its order.
#[rustfmt::skip]
const CASES: [Case; 48] = [
    // The user's maximum quality is the original.
    (FLAC, Original, NONE, true, ORIGINAL),
    (FLAC, Original, web(Some(Original), Some(Ogg)), true, ORIGINAL),
    (FLAC, Original, web(Some(Kbps320), Some(Ogg)), true, Ok(Transcode(Mp3_320))),
    (FLAC, Original, web(Some(Kbps128), Some(Ogg)), true, Ok(Transcode(Opus128(Ogg)))),
    (FLAC, Original, web(Some(Kbps128), None), true, Ok(Transcode(Mp3_128))),
    (MP3_256, Original, web(Some(Kbps320), None), true, ORIGINAL),
    (FLAC, Original, app(None, Some(Format::Mp3)), true, Ok(Transcode(Mp3_320))),
    (MP3_320, Original, app(None, Some(Format::Mp3)), true, ORIGINAL),
    (AAC_256, Original, app(None, Some(Format::Mp3)), true, Ok(Transcode(Mp3_128))),
    (FLAC, Original, app(None, Some(Format::Opus)), true, Ok(Transcode(Opus128(Ogg)))),
    (OPUS_96, Original, app(None, Some(Format::Opus)), true, ORIGINAL),
    (FLAC, Original, app(Some(320), None), true, Ok(Transcode(Mp3_320))),
    (MP3_256, Original, app(Some(192), None), true, Ok(Transcode(Mp3_128))),
    (AAC_256, Original, app(Some(256), None), true, ORIGINAL),
    (FLAC, Original, app(Some(0), None), true, ORIGINAL),
    (FLAC, Original, app(Some(128), Some(Format::Raw)), true, ORIGINAL),
    (FLAC, Original, web(Some(Kbps128), Some(Ogg)), false, ORIGINAL),
    // 320 kbps.
    (FLAC, Kbps320, NONE, true, Ok(Transcode(Mp3_320))),
    (VORBIS, Kbps320, NONE, true, Ok(Transcode(Mp3_320))),
    (MP3_320, Kbps320, NONE, true, ORIGINAL),
    (AAC_256, Kbps320, web(None, Some(Ogg)), true, ORIGINAL),
    (FLAC, Kbps320, web(Some(Original), Some(Ogg)), true, Ok(Transcode(Mp3_320))),
    (FLAC, Kbps320, web(Some(Kbps128), Some(Webm)), true, Ok(Transcode(Opus128(Webm)))),
    (FLAC, Kbps320, app(Some(1000), None), true, Ok(Transcode(Mp3_320))),
    (FLAC, Kbps320, app(None, Some(Format::Opus)), true, Ok(Transcode(Opus128(Ogg)))),
    (FLAC, Kbps320, app(None, Some(Format::Raw)), true, Err(Refusal::RawNeedsOriginal)),
    (MP3_256, Kbps320, NONE, false, ORIGINAL),
    (FLAC, Kbps320, NONE, false, Err(Refusal::NoTranscoding)),
    (MP3_256, Kbps320, web(Some(Kbps128), Some(Ogg)), false, ORIGINAL),
    (AAC_256, Kbps320, app(Some(128), Some(Format::Mp3)), false, ORIGINAL),
    // 128 kbps.
    (FLAC, Kbps128, web(None, Some(Webm)), true, Ok(Transcode(Opus128(Webm)))),
    (FLAC, Kbps128, web(None, Some(Ogg)), true, Ok(Transcode(Opus128(Ogg)))),
    (FLAC, Kbps128, web(None, None), true, Ok(Transcode(Mp3_128))),
    (MP3_320, Kbps128, web(None, Some(Ogg)), true, Ok(Transcode(Opus128(Ogg)))),
    (MP3_128, Kbps128, web(None, Some(Ogg)), true, ORIGINAL),
    (AAC_96, Kbps128, NONE, true, ORIGINAL),
    (FLAC, Kbps128, web(Some(Kbps320), None), true, Ok(Transcode(Mp3_128))),
    (FLAC, Kbps128, app(Some(320), None), true, Ok(Transcode(Mp3_128))),
    (FLAC, Kbps128, app(None, Some(Format::Mp3)), true, Ok(Transcode(Mp3_128))),
    (MP3_128, Kbps128, app(None, Some(Format::Opus)), true, Ok(Transcode(Opus128(Ogg)))),
    (AAC_96, Kbps128, NONE, false, ORIGINAL),
    (FLAC, Kbps128, NONE, false, Err(Refusal::NoTranscoding)),
    (MP3_320, Kbps128, app(Some(64), None), false, Err(Refusal::NoTranscoding)),
    (FLAC, Kbps128, app(None, Some(Format::Raw)), true, Err(Refusal::RawNeedsOriginal)),
    // A browser that cannot decode the file.
    (ALAC, Original, undecodable(Some(Ogg)), true, Ok(Transcode(Mp3_320))),
    (MP3_256, Original, undecodable(None), true, Ok(Transcode(Mp3_128))),
    (ALAC, Kbps128, undecodable(Some(Ogg)), true, Ok(Transcode(Opus128(Ogg)))),
    (ALAC, Original, undecodable(Some(Ogg)), false, ORIGINAL),
];

/// The web player, at `auto`, in a browser that cannot decode the format of the file.
const fn undecodable(opus: Option<crate::transcode::Container>) -> Request {
    Request {
        undecodable: true,
        ..web(None, opus)
    }
}

#[test]
fn formats_are_named_by_codec_and_pcm_by_container() {
    assert_eq!(format("alac", "mp4"), "alac");
    assert_eq!(format("aac", "mp4"), "aac");
    assert_eq!(format("pcm", "aiff"), "aiff");
    assert_eq!(format("pcm", "wav"), "wav");
    assert_eq!(format("wavpack", "wv"), "wavpack");
}

#[test]
fn every_case_of_the_table() {
    for (row, (source, user_max, request, transcoding, expected)) in CASES.into_iter().enumerate() {
        let got = decide(source, user_max, request, transcoding);
        assert_eq!(
            got,
            expected,
            "row {} of the table: {source:?}, {user_max:?}, {request:?}",
            row + 1
        );
    }
}

#[test]
fn the_client_never_raises_the_quality() {
    let sources = [
        FLAC, MP3_320, MP3_256, MP3_128, AAC_256, AAC_96, OPUS_96, VORBIS,
    ];
    let qualities = [None, Some(Original), Some(Kbps320), Some(Kbps128)];
    for source in sources {
        for user_max in [Original, Kbps320, Kbps128] {
            let alone = decide(source, user_max, NONE, true).unwrap();
            for quality in qualities {
                for opus in [None, Some(Ogg)] {
                    let asked = decide(source, user_max, web(quality, opus), true).unwrap();
                    assert!(
                        rank(asked) <= rank(alone),
                        "{source:?} {user_max:?} {quality:?}"
                    );
                }
            }
        }
    }
}

/// How much a stream can carry: the original above 320 above 128.
fn rank(stream: Stream) -> u8 {
    match stream {
        Stream::Original => 3,
        Stream::Transcode(Mp3_320) => 2,
        Stream::Transcode(_) => 1,
    }
}

#[test]
fn the_names_of_the_header() {
    assert_eq!(Stream::Original.name(), "original");
    assert_eq!(Stream::Transcode(Mp3_320).name(), "mp3_320");
    assert_eq!(Stream::Transcode(Opus128(Webm)).name(), "opus_128");
}

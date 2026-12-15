//! The audio formats of the library (everything but DSD) and the encoders that produce them.

use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

/// How a format is encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoder {
    /// ffmpeg with these codec arguments.
    Ffmpeg(&'static [&'static str]),
    /// ffmpeg to WAV, then `mac` (Monkey's Audio): ffmpeg reads APE but cannot write it.
    MonkeysAudio,
}

/// A supported audio format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    /// Stable name, used by the scenario catalog.
    pub name: &'static str,
    /// File extension, without the dot.
    pub ext: &'static str,
    pub sample_rate: u32,
    pub encoder: Encoder,
}

/// A short stereo sine tone. A different frequency or length gives a different content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tone {
    pub frequency: u32,
    pub seconds: u32,
}

const fn ffmpeg(
    name: &'static str,
    ext: &'static str,
    sample_rate: u32,
    args: &'static [&'static str],
) -> Format {
    Format {
        name,
        ext,
        sample_rate,
        encoder: Encoder::Ffmpeg(args),
    }
}

pub const FORMATS: &[Format] = &[
    ffmpeg(
        "flac-16-44",
        "flac",
        44_100,
        &["-c:a", "flac", "-sample_fmt", "s16"],
    ),
    ffmpeg(
        "flac-24-96",
        "flac",
        96_000,
        &[
            "-c:a",
            "flac",
            "-sample_fmt",
            "s32",
            "-bits_per_raw_sample",
            "24",
        ],
    ),
    ffmpeg("alac", "m4a", 44_100, &["-c:a", "alac"]),
    ffmpeg("aac", "m4a", 44_100, &["-c:a", "aac", "-b:a", "256k"]),
    ffmpeg(
        "mp3-cbr-320",
        "mp3",
        44_100,
        &["-c:a", "libmp3lame", "-b:a", "320k"],
    ),
    ffmpeg(
        "mp3-vbr",
        "mp3",
        44_100,
        &["-c:a", "libmp3lame", "-q:a", "2"],
    ),
    ffmpeg("opus", "opus", 48_000, &["-c:a", "libopus", "-b:a", "128k"]),
    ffmpeg("vorbis", "ogg", 44_100, &["-c:a", "libvorbis", "-q:a", "5"]),
    ffmpeg("wav", "wav", 44_100, &["-c:a", "pcm_s16le"]),
    ffmpeg("aiff", "aiff", 44_100, &["-c:a", "pcm_s16be"]),
    ffmpeg("wavpack", "wv", 44_100, &["-c:a", "wavpack"]),
    Format {
        name: "ape",
        ext: "ape",
        sample_rate: 44_100,
        encoder: Encoder::MonkeysAudio,
    },
];

/// The format with this name.
pub fn by_name(name: &str) -> Option<&'static Format> {
    FORMATS.iter().find(|f| f.name == name)
}

/// Writes `tone` to `out` in `format`.
pub fn encode(format: &Format, tone: Tone, out: &Path) -> io::Result<()> {
    match format.encoder {
        Encoder::Ffmpeg(args) => run_ffmpeg(format, tone, args, out),
        Encoder::MonkeysAudio => {
            let wav = out.with_extension("tmp.wav");
            run_ffmpeg(format, tone, &["-c:a", "pcm_s16le"], &wav)?;
            let encoded = run(Command::new("mac").arg(&wav).arg(out).arg("-c2000"));
            fs::remove_file(&wav)?;
            encoded
        }
    }
}

fn run_ffmpeg(format: &Format, tone: Tone, args: &[&str], out: &Path) -> io::Result<()> {
    let source = format!(
        "sine=frequency={}:duration={}:sample_rate={}",
        tone.frequency, tone.seconds, format.sample_rate
    );
    run(Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(source)
        // bitexact: no random Ogg stream serial and no encoder version, so a tone gives the same bytes.
        .args(["-ac", "2", "-fflags", "+bitexact"])
        .args(args)
        .arg(out))
}

/// Runs a tool; a failure carries the tool name and its error output.
pub(crate) fn run(command: &mut Command) -> io::Result<()> {
    let program = command.get_program().to_string_lossy().into_owned();
    let output = command.output().map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("{program}: {e} (is it in PATH? run inside nix develop)"),
        )
    })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{program} failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

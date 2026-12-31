//! Transcoding with ffmpeg. ffmpeg and ffprobe are checked at start: without them, or
//! without the encoders `libmp3lame` and `libopus`, transcoding is off and tracks play as their
//! original files. At most `transcode.max_concurrent` processes run at once, and at most half of
//! them (2 at least) for one user. See docs/streaming.md.

mod detect;
mod process;
mod source;

use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use futures_util::Stream;
use melodico_core::metrics::encoder::Encoding;
use melodico_core::metrics::metrics;
use tokio::sync::{AcquireError, Semaphore};
use tokio_util::sync::CancellationToken;

use source::Source;

/// The encoders the profiles use.
pub const ENCODERS: [&str; 2] = ["libmp3lame", "libopus"];
/// How long a transcode waits for a free slot before it is refused.
const WAIT: Duration = Duration::from_secs(2);
/// How long ffmpeg may go without output while the client waits for it.
const IDLE: Duration = Duration::from_secs(30);
/// How long the client may take no output. One that plays takes it in steps: its socket accepts more
/// only once a third of the buffer is free, up to 1.4 MB, and a browser reads about 1 MB at a time.
/// At 128 kbit/s Chromium and Firefox took nothing for up to 206 s, and at 320 kbit/s for 77 s.
const STALLED: Duration = Duration::from_mins(5);
/// The sample rates of a transcode in MP3, the nearest to that of the source. Below 32 kHz LAME lowers
/// the bit rate to 160 kbit/s at most, and below 16 kHz to 64: an estimated length would be twice the
/// audio.
const MP3_RATES: &str = "aformat=sample_rates=44100|48000|32000";

/// What a transcode produces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// MP3 at 320 kbit/s.
    Mp3_320,
    /// MP3 at 128 kbit/s.
    Mp3_128,
    /// Opus at 128 kbit/s.
    Opus128(Container),
}

/// The container of Opus: Ogg, or `WebM` for Safari.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Ogg,
    Webm,
}

impl Profile {
    /// The name of the profile: `mp3_320`, `mp3_128` or `opus_128`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Profile::Mp3_320 => "mp3_320",
            Profile::Mp3_128 => "mp3_128",
            Profile::Opus128(_) => "opus_128",
        }
    }

    /// The media type of the output.
    #[must_use]
    pub fn content_type(self) -> &'static str {
        match self {
            Profile::Mp3_320 | Profile::Mp3_128 => "audio/mpeg",
            Profile::Opus128(Container::Ogg) => "audio/ogg",
            Profile::Opus128(Container::Webm) => "audio/webm",
        }
    }

    /// The encoder, its bit rate and the container.
    fn codec(self) -> [&'static str; 6] {
        match self {
            Profile::Mp3_320 => ["-c:a", "libmp3lame", "-b:a", "320k", "-f", "mp3"],
            Profile::Mp3_128 => ["-c:a", "libmp3lame", "-b:a", "128k", "-f", "mp3"],
            Profile::Opus128(Container::Ogg) => ["-c:a", "libopus", "-b:a", "128k", "-f", "ogg"],
            Profile::Opus128(Container::Webm) => ["-c:a", "libopus", "-b:a", "128k", "-f", "webm"],
        }
    }
}

/// An input by path or a securely opened, seekable file.
pub enum Input<'a> {
    Path(&'a Path),
    Open(std::fs::File),
}

/// The arguments of ffmpeg that send the first audio stream of `file` in `profile` to stdout,
/// without tags, covers or video, from `offset` seconds: `-ss` before `-i` seeks in the input.
fn args(file: &Path, profile: Profile, offset: f64) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-nostdin", "-hide_banner", "-loglevel", "error"]
        .map(OsString::from)
        .to_vec();
    if offset > 0.0 {
        args.extend(["-ss".into(), format!("{offset:.3}").into()]);
    }
    args.extend(["-i".into(), file.into()]);
    let common = ["-map", "0:a:0", "-vn", "-map_metadata", "-1"];
    // The same bytes at each run. After a network error Chromium asks again and joins the new stream to
    // the bytes it has: at a new serial number of Ogg, random without this, it ended the track.
    let exact = ["-fflags", "+bitexact"];
    let rates: &[&str] = match profile {
        Profile::Mp3_320 | Profile::Mp3_128 => &["-af", MP3_RATES],
        Profile::Opus128(_) => &[],
    };
    args.extend(
        common
            .iter()
            .chain(&exact)
            .chain(rates)
            .chain(&profile.codec())
            .map(OsString::from),
    );
    args.push("pipe:1".into());
    args
}

/// Why a transcode did not start.
#[derive(Debug)]
pub enum Refused {
    /// Every slot, or every slot of the user, stayed taken while the transcode waited.
    Busy,
    /// ffmpeg did not start.
    Spawn(io::Error),
}

/// Runs ffmpeg, at most `max_concurrent` processes at once.
#[derive(Debug)]
pub struct Transcoder {
    ffmpeg: PathBuf,
    slots: Arc<Semaphore>,
    /// The slots of each user, [`Transcoder::per_user`] each: one user cannot hold them all.
    users: Mutex<HashMap<i64, Arc<Semaphore>>>,
    per_user: usize,
    wait: Duration,
    idle: Duration,
    stalled: Duration,
}

impl Transcoder {
    /// The transcoder of `ffmpeg`, once `ffmpeg` and `ffprobe` answer `-version` and `ffmpeg` has
    /// the encoders of the profiles. Else why not, for the log.
    ///
    /// # Errors
    /// A program that is missing, fails or takes over 10 s, or an encoder that is missing.
    pub async fn detect(
        ffmpeg: &Path,
        ffprobe: &Path,
        max_concurrent: NonZeroUsize,
    ) -> Result<Transcoder, String> {
        detect::check(ffmpeg, ffprobe).await?;
        Ok(Transcoder::new(ffmpeg, max_concurrent, WAIT, IDLE))
    }

    fn new(ffmpeg: &Path, max_concurrent: NonZeroUsize, wait: Duration, idle: Duration) -> Self {
        metrics().playback_capacity(max_concurrent.get());
        Transcoder {
            ffmpeg: ffmpeg.to_path_buf(),
            slots: Arc::new(Semaphore::new(max_concurrent.get())),
            users: Mutex::default(),
            // A track and the next one, which the web player loads before the end of the first.
            per_user: (max_concurrent.get() / 2).max(2),
            wait,
            idle,
            stalled: STALLED,
        }
    }

    /// The output of ffmpeg on `file` in `profile` from `offset` seconds (finite, 0 or more), in
    /// chunks as they are taken. Dropping the
    /// stream kills ffmpeg and frees its slot. An error ends the stream: ffmpeg failed or could not read
    /// the whole file (its errors go to the log), sent nothing for 30 s, or the client took nothing for
    /// 5 minutes.
    ///
    /// # Errors
    /// [`Refused::Busy`] when the slots of `user`, or every slot, stay taken for 2 s;
    /// [`Refused::Spawn`] when ffmpeg does not start.
    pub async fn start(
        &self,
        user: i64,
        file: &Path,
        profile: Profile,
        offset: f64,
    ) -> Result<impl Stream<Item = io::Result<Bytes>> + Send + 'static, Refused> {
        self.start_input(user, Input::Path(file), profile, offset)
            .await
    }

    /// Like [`Self::start`], also accepting an open file without resolving its path again.
    pub async fn start_input(
        &self,
        user: i64,
        input: Input<'_>,
        profile: Profile,
        offset: f64,
    ) -> Result<impl Stream<Item = io::Result<Bytes>> + Send + 'static, Refused> {
        self.playback(user, input, profile, offset, CancellationToken::new())
            .await
    }

    /// Like [`Self::start_input`], with the server shutdown signal for distinguishing
    /// a receiver closed by shutdown from a regular disconnection.
    pub async fn playback(
        &self,
        user: i64,
        input: Input<'_>,
        profile: Profile,
        offset: f64,
        stopping: CancellationToken,
    ) -> Result<impl Stream<Item = io::Result<Bytes>> + Send + 'static, Refused> {
        let mine = self.user_slots(user);
        let mut admission = metrics().admission();
        let slots = async {
            let mine = mine.acquire_owned().await?;
            admission.global();
            Ok::<_, AcquireError>([self.slots.clone().acquire_owned().await?, mine])
        };
        let Ok(Ok(slots)) = tokio::time::timeout(self.wait, slots).await else {
            admission.busy();
            return Err(Refused::Busy);
        };
        let slots = (slots, admission.admitted());
        let encoding = match profile {
            Profile::Mp3_128 => Encoding::Mp3_128,
            Profile::Mp3_320 => Encoding::Mp3_320,
            Profile::Opus128(_) => Encoding::Opus128,
        };
        let encoder = metrics().encoder(encoding, stopping);
        let (args, input) = match input {
            Input::Path(path) => {
                let source = Source::Path(path.to_path_buf());
                (args(path, profile, offset), (Stdio::null(), source))
            }
            Input::Open(file) => {
                // fd: keeps seeking on a regular file. Disable nested network and file URLs.
                let mut argv = args(Path::new("fd:"), profile, offset);
                argv.splice(0..0, ["-protocol_whitelist".into(), "fd".into()]);
                let source = Source::Open(file.try_clone().map_err(Refused::Spawn)?);
                (argv, (Stdio::from(file), source))
            }
        };
        let limits = (self.idle, self.stalled);
        process::run(&self.ffmpeg, args, input, slots, limits, encoder).map_err(Refused::Spawn)
    }

    /// The slots of `user`.
    fn user_slots(&self, user: i64) -> Arc<Semaphore> {
        let mut users = self.users.lock().unwrap_or_else(PoisonError::into_inner);
        users
            .entry(user)
            .or_insert_with(|| Arc::new(Semaphore::new(self.per_user)))
            .clone()
    }

    /// The free slots, and the users with slots of their own: these stay in the map when their
    /// transcodes end. For the tests of the crates that use this one.
    #[cfg(any(test, feature = "test-util"))]
    pub fn usage(&self) -> (usize, usize) {
        let users = self.users.lock().unwrap_or_else(PoisonError::into_inner);
        (self.slots.available_permits(), users.len())
    }
}

#[cfg(test)]
mod tests;

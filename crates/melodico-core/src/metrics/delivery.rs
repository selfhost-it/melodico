//! A delivery starts when the application opens a response body. The last
//! byte of a known-length body can be the last poll made by the HTTP layer.

use std::time::{Duration, Instant};

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::Histogram;
use prometheus_client::registry::Unit;
use tokio_util::sync::CancellationToken;

use super::{Domain, Metrics};

#[derive(Clone, Copy, Debug)]
pub enum Api {
    Rest,
    Subsonic,
}

impl Api {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rest => "rest",
            Self::Subsonic => "subsonic",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum File {
    Music,
    Audiobook,
}

impl File {
    pub fn label(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Audiobook => "audiobook",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Playback {
    Original(File),
    Transcode(File),
    Radio,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Stream {
    medium: &'static str,
    api: &'static str,
    mode: &'static str,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct End {
    medium: &'static str,
    api: &'static str,
    mode: &'static str,
    result: &'static str,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Timing {
    medium: &'static str,
    mode: &'static str,
}

pub(super) fn session() -> Histogram {
    Histogram::new([
        0.5, 1., 2., 5., 10., 30., 60., 120., 300., 600., 1200., 1800., 3600., 7200., 14400.,
    ])
}

pub(super) fn startup() -> Histogram {
    Histogram::new([
        0.025, 0.05, 0.1, 0.2, 0.4, 0.75, 1., 1.5, 2., 3., 5., 8., 15., 30., 60.,
    ])
}

pub(super) struct Audio {
    started: Family<Stream, Counter>,
    active: Family<Stream, Gauge>,
    bytes: Family<Stream, Counter>,
    first: Family<Timing, Histogram>,
    duration: Family<Timing, Histogram>,
    ended: Family<End, Counter>,
}

impl Audio {
    pub(super) fn register(domain: &mut Domain<'_>) -> Self {
        let audio = Self {
            started: Family::default(),
            active: Family::default(),
            bytes: Family::default(),
            first: Family::new_with_constructor(startup),
            duration: Family::new_with_constructor(session),
            ended: Family::default(),
        };
        domain.register(
            "audio_streams_started",
            "Playback bodies opened",
            audio.started.clone(),
        );
        domain.register(
            "audio_streams_active",
            "Playback bodies still open",
            audio.active.clone(),
        );
        domain.register_with_unit(
            "audio",
            "Playback bytes offered to HTTP",
            Unit::Bytes,
            audio.bytes.clone(),
        );
        domain.register_with_unit(
            "audio_first_chunk",
            "Body open to first nonempty playback chunk",
            Unit::Seconds,
            audio.first.clone(),
        );
        domain.register_with_unit(
            "audio_stream_duration",
            "Playback body lifetime",
            Unit::Seconds,
            audio.duration.clone(),
        );
        domain.register(
            "audio_streams_ended",
            "Playback bodies by terminal outcome",
            audio.ended.clone(),
        );
        audio
    }
}

impl Metrics {
    /// Start a playback observation. The advertised length is a completion
    /// boundary only. Only actual chunks contribute to the byte counter.
    pub fn playback(
        &self,
        source: Playback,
        api: Api,
        length: Option<u64>,
        stopping: CancellationToken,
    ) -> Transfer {
        let (medium, mode) = match source {
            Playback::Original(file) => (file.label(), "original"),
            Playback::Transcode(file) => (file.label(), "transcode"),
            Playback::Radio => ("radio", "live"),
        };
        let api = api.label();
        let stream = Stream { medium, api, mode };
        let timing = Timing { medium, mode };
        self.audio.started.get_or_create(&stream).inc();
        let ended = self.audio.ended.clone();
        let handles = Handles {
            active: self.audio.active.get_or_create_owned(&stream),
            bytes: self.audio.bytes.get_or_create_owned(&stream),
            first: Some(self.audio.first.get_or_create_owned(&timing)),
            duration: self.audio.duration.get_or_create_owned(&timing),
            finish: Box::new(move |result| {
                ended
                    .get_or_create(&End {
                        medium,
                        api,
                        mode,
                        result,
                    })
                    .inc();
            }),
        };
        Transfer::start(handles, length, matches!(source, Playback::Radio), stopping)
    }
}

pub(super) struct Handles {
    pub(super) active: Gauge,
    pub(super) bytes: Counter,
    pub(super) first: Option<Histogram>,
    pub(super) duration: Histogram,
    pub(super) finish: Box<dyn FnOnce(&'static str) + Send + Sync>,
}

/// One response in progress. No label construction or registry lookup per chunk.
#[must_use]
pub struct Transfer {
    handles: Option<Handles>,
    started: Instant,
    last_flush: Instant,
    pending: u64,
    remaining: Option<u64>,
    live: bool,
    stopping: CancellationToken,
}

impl Transfer {
    pub(super) fn start(
        handles: Handles,
        length: Option<u64>,
        live: bool,
        stopping: CancellationToken,
    ) -> Self {
        let started = Instant::now();
        handles.active.inc();
        let mut transfer = Self {
            handles: Some(handles),
            started,
            last_flush: started,
            pending: 0,
            remaining: length,
            live,
            stopping,
        };
        if length == Some(0) {
            transfer.finish("complete");
        }
        transfer
    }

    /// The caller is returning this many bytes to the HTTP body consumer.
    pub fn chunk(&mut self, len: usize) {
        let Some(handles) = self.handles.as_mut() else {
            return;
        };
        if len == 0 {
            return;
        }
        let now = Instant::now();
        if let Some(first) = handles.first.take() {
            first.observe(now.duration_since(self.started).as_secs_f64());
        }
        let len = len as u64;
        self.pending += len;
        if self.pending >= 1024 * 1024
            || now.duration_since(self.last_flush) >= Duration::from_secs(1)
        {
            handles.bytes.inc_by(std::mem::take(&mut self.pending));
            self.last_flush = now;
        }
        if let Some(left) = &mut self.remaining {
            let exceeds = len > *left;
            *left = left.saturating_sub(len);
            if *left == 0 {
                self.finish(if exceeds { "unknown" } else { "complete" });
            }
        }
    }

    /// An explicit EOF or body error, including termination at shutdown.
    pub fn end(&mut self, error: bool) {
        self.finish(if self.stopping.is_cancelled() {
            "shutdown"
        } else if error {
            "io_error"
        } else if self.live {
            "upstream_end"
        } else if self.remaining.is_some() {
            "short_read"
        } else {
            "complete"
        });
    }

    fn finish(&mut self, result: &'static str) {
        if let Some(handles) = self.handles.take() {
            handles.bytes.inc_by(self.pending);
            handles
                .duration
                .observe(self.started.elapsed().as_secs_f64());
            (handles.finish)(result);
            handles.active.dec();
        }
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        self.finish(if self.stopping.is_cancelled() {
            "shutdown"
        } else {
            "early_close"
        });
    }
}

#[cfg(test)]
mod tests;

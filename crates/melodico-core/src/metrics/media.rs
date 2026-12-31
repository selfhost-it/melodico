use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::registry::Unit;

use super::{Domain, Metrics};

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Cache {
    cache: &'static str,
}

#[derive(Default)]
pub(super) struct Media {
    streams: Gauge,
    transcodes: Gauge,
    caches: Family<Cache, Gauge>,
}

impl Media {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let media = Self::default();
        registry.register(
            "streams_active",
            "Audio streams being sent",
            media.streams.clone(),
        );
        registry.register(
            "transcodes_active",
            "ffmpeg transcodes running",
            media.transcodes.clone(),
        );
        registry.register_with_unit(
            "cache",
            "Bytes the caches on disk take",
            Unit::Bytes,
            media.caches.clone(),
        );
        media
    }
}

impl Metrics {
    /// An audio response, including downloads, until the guard drops.
    pub fn stream(&self) -> ActiveStream {
        ActiveStream::start(&self.media.streams)
    }

    /// A transcode response until the guard drops.
    pub fn transcode(&self) -> ActiveStream {
        ActiveStream::start(&self.media.transcodes)
    }

    /// Latest disk use of the image cache.
    pub fn cache_bytes(&self, cache: &'static str, bytes: u64) {
        if cache == "images" {
            self.media
                .caches
                .get_or_create(&Cache { cache })
                .set(i64::try_from(bytes).unwrap_or(i64::MAX));
        }
    }
}

/// A response guard accounts for completion, cancellation and errors exactly once.
#[derive(Debug)]
pub struct ActiveStream(Gauge);

impl ActiveStream {
    fn start(gauge: &Gauge) -> Self {
        gauge.inc();
        Self(gauge.clone())
    }
}

impl Drop for ActiveStream {
    fn drop(&mut self) {
        self.0.dec();
    }
}

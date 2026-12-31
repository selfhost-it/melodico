//! Downloads reuse the body observer without entering playback series.
use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::Histogram;
use prometheus_client::registry::Unit;
use tokio_util::sync::CancellationToken;

use super::delivery::{Handles, Transfer, session};
use super::{Domain, Metrics};

#[derive(Clone, Copy, Debug)]
pub enum Download {
    Track,
    AlbumZip,
    Book,
    BookZip,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Kind {
    kind: &'static str,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct End {
    kind: &'static str,
    result: &'static str,
}

pub(super) struct Downloads {
    active: Family<Kind, Gauge>,
    bytes: Family<Kind, Counter>,
    duration: Family<Kind, Histogram>,
    ended: Family<End, Counter>,
}

impl Downloads {
    pub(super) fn register(domain: &mut Domain<'_>) -> Self {
        let downloads = Self {
            active: Family::default(),
            bytes: Family::default(),
            duration: Family::new_with_constructor(session),
            ended: Family::default(),
        };
        domain.register(
            "downloads_active",
            "Downloads still open",
            downloads.active.clone(),
        );
        domain.register_with_unit(
            "download",
            "Download bytes offered to HTTP including archive overhead",
            Unit::Bytes,
            downloads.bytes.clone(),
        );
        domain.register_with_unit(
            "download_duration",
            "Download body lifetime",
            Unit::Seconds,
            downloads.duration.clone(),
        );
        domain.register(
            "downloads",
            "Downloads by terminal outcome",
            downloads.ended.clone(),
        );
        downloads
    }
}

impl Metrics {
    pub fn download(
        &self,
        source: Download,
        length: Option<u64>,
        stopping: CancellationToken,
    ) -> Transfer {
        let kind = match source {
            Download::Track => "track_file",
            Download::AlbumZip => "album_zip",
            Download::Book => "audiobook_file",
            Download::BookZip => "audiobook_zip",
        };
        let label = Kind { kind };
        let ended = self.downloads.ended.clone();
        let handles = Handles {
            active: self.downloads.active.get_or_create_owned(&label),
            bytes: self.downloads.bytes.get_or_create_owned(&label),
            first: None,
            duration: self.downloads.duration.get_or_create_owned(&label),
            finish: Box::new(move |result| {
                ended.get_or_create(&End { kind, result }).inc();
            }),
        };
        Transfer::start(handles, length, false, stopping)
    }
}

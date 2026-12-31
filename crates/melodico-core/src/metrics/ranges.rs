use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;

use super::delivery::{Api, File};
use super::{Domain, Metrics};

#[derive(Clone, Copy, Debug)]
pub enum Selection {
    Full,
    Partial,
    Ignored,
    NotModified,
    Unsatisfiable,
    Offset,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Range {
    medium: &'static str,
    api: &'static str,
    result: &'static str,
}

pub(super) struct Ranges(Family<Range, Counter>);

impl Ranges {
    pub(super) fn register(domain: &mut Domain<'_>) -> Self {
        let ranges = Family::default();
        domain.register(
            "audio_range_requests",
            "File playback requests by range decision",
            ranges.clone(),
        );
        Self(ranges)
    }
}

impl Metrics {
    /// Record the range decision once, even for an original with no body.
    pub fn audio_range(&self, file: File, api: Api, selection: Selection) {
        let result = match selection {
            Selection::Full => "full",
            Selection::Partial => "partial",
            Selection::Ignored => "ignored",
            Selection::NotModified => "not_modified",
            Selection::Unsatisfiable => "unsatisfiable",
            Selection::Offset => "offset",
        };
        self.ranges
            .0
            .get_or_create(&Range {
                medium: file.label(),
                api: api.label(),
                result,
            })
            .inc();
    }
}

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{counter::Counter, family::Family};

use super::{Domain, Metrics};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Failure {
    reason: &'static str,
}

#[derive(Clone, Copy)]
pub enum FailureKind {
    Missing,
    Unreadable,
    InvalidOffset,
    Other,
}

pub(super) struct Media(Family<Failure, Counter>);

impl Media {
    pub(super) fn register(domain: &mut Domain<'_>) -> Self {
        let failures = Family::default();
        domain.register(
            "audiobook_media_errors",
            "Audiobook media selection and opening failures",
            failures.clone(),
        );
        Self(failures)
    }
}

impl Metrics {
    pub fn book_failure(&self, kind: FailureKind) {
        let reason = match kind {
            FailureKind::Missing => "missing",
            FailureKind::Unreadable => "unreadable",
            FailureKind::InvalidOffset => "invalid_offset",
            FailureKind::Other => "other",
        };
        self.book_media.0.get_or_create(&Failure { reason }).inc();
    }
}

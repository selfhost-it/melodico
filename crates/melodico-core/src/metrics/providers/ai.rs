//! Local decisions and provider-reported usage have different denominators.
use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{counter::Counter, family::Family};

use super::{Domain, Operation, Outcome, metrics};
use crate::ai::Function;

#[derive(Clone, PartialEq, Eq, Hash, Debug, EncodeLabelSet)]
struct Denial {
    feature: &'static str,
    reason: &'static str,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, EncodeLabelSet)]
struct Tokens {
    provider: &'static str,
    direction: &'static str,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, EncodeLabelSet)]
struct Report {
    provider: &'static str,
    result: &'static str,
}

pub(super) struct Ai {
    rejections: Family<Denial, Counter>,
    tokens: Family<Tokens, Counter>,
    images: Family<Report, Counter>,
    reports: Family<Report, Counter>,
}

impl Ai {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let rejections = Family::default();
        registry.register(
            "ai_rejections",
            "AI calls refused locally",
            rejections.clone(),
        );
        let tokens = Family::default();
        registry.register(
            "ai_tokens",
            "Tokens explicitly reported by providers",
            tokens.clone(),
        );
        let images = Family::default();
        registry.register(
            "ai_images",
            "Image generation invocations by outcome",
            images.clone(),
        );
        let reports = Family::default();
        registry.register(
            "ai_usage_reports",
            "Completeness of generation token reports",
            reports.clone(),
        );
        Self {
            rejections,
            tokens,
            images,
            reports,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Rejection {
    Configuration,
    Quota,
    Other,
}

impl Rejection {
    pub fn record(self, function: Function) {
        let feature = if function.image() { "image" } else { "text" };
        let reason = match self {
            Self::Configuration => "configuration",
            Self::Quota => "quota",
            Self::Other => "other",
        };
        metrics()
            .providers
            .ai
            .rejections
            .get_or_create(&Denial { feature, reason })
            .inc();
    }
}

impl Operation {
    /// Record one generation reply. No estimates from totals, sizes or costs.
    pub fn usage(self, input: Option<u64>, output: Option<u64>) {
        if !matches!(self, Self::Text(_) | Self::OpenAiImage | Self::GoogleImage) {
            return;
        }
        let provider = self.request().service;
        let ai = &metrics().providers.ai;
        let result = match (input, output) {
            (Some(_), Some(_)) => "present",
            (None, None) => "missing",
            _ => "partial",
        };
        ai.reports.get_or_create(&Report { provider, result }).inc();
        for (direction, amount) in [("input", input), ("output", output)] {
            if let Some(count) = amount {
                ai.tokens
                    .get_or_create(&Tokens {
                        provider,
                        direction,
                    })
                    .inc_by(count);
            }
        }
    }

    pub(super) fn image_result(self, outcome: Outcome) {
        if matches!(self, Self::OpenAiImage | Self::GoogleImage) {
            let provider = self.request().service;
            let result = if outcome == Outcome::Ok {
                "ok"
            } else {
                "error"
            };
            metrics()
                .providers
                .ai
                .images
                .get_or_create(&Report { provider, result })
                .inc();
        }
    }
}

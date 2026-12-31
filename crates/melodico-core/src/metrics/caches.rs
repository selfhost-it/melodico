//! Reuse of processed data. Never use a key, path or source as a label.
mod computation;
pub use computation::{Build, Completion};

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{counter::Counter, family::Family};

use super::{Domain, metrics};

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Lookup {
    cache: &'static str,
    result: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Eviction {
    cache: &'static str,
    reason: &'static str,
}

pub(super) struct Caches {
    computations: computation::Computations,
    lookups: Family<Lookup, Counter>,
    evictions: Family<Eviction, Counter>,
}

impl Caches {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let lookups = Family::default();
        registry.register("cache_lookups", "Cache reuse decisions", lookups.clone());
        let evictions = Family::default();
        registry.register(
            "cache_evictions",
            "Entries removed by cache policy",
            evictions.clone(),
        );
        Self {
            computations: computation::Computations::register(registry),
            lookups,
            evictions,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Cache {
    Cover,
    BookCover,
    Portrait,
    StationLogo,
    Collage,
    Waveform,
}

#[derive(Clone, Copy)]
pub enum Reuse {
    Hit,
    Miss,
    Invalid,
    Error,
    Negative,
}

impl Cache {
    fn name(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::BookCover => "book_cover",
            Self::Portrait => "portrait",
            Self::StationLogo => "station_logo",
            Self::Collage => "collage",
            Self::Waveform => "waveform",
        }
    }

    pub fn lookup(self, outcome: Reuse) {
        outcome.record(self.name());
    }
}

impl Reuse {
    pub fn lyrics(self) {
        self.record("lyrics");
    }
    pub fn metadata(self) {
        self.record("metadata");
    }

    fn record(self, cache: &'static str) {
        let result = match self {
            Reuse::Hit => "hit",
            Reuse::Miss => "miss",
            Reuse::Invalid => "invalid",
            Reuse::Error => "error",
            Reuse::Negative => "negative",
        };
        metrics()
            .caches
            .lookups
            .get_or_create(&Lookup { cache, result })
            .inc();
    }
}

/// A variant is shared by hash. Eviction cannot infer the request that produced it.
pub fn image_evicted() {
    metrics()
        .caches
        .evictions
        .get_or_create(&Eviction {
            cache: "images",
            reason: "size",
        })
        .inc();
}

/// The collage worker discards a previously reusable input mapping.
pub fn collage_invalidated() {
    metrics()
        .caches
        .evictions
        .get_or_create(&Eviction {
            cache: "collage",
            reason: "invalidated",
        })
        .inc();
}

/// A search answer actually left the bounded metadata queue.
pub fn search_evicted(expired: bool) {
    metrics()
        .caches
        .evictions
        .get_or_create(&Eviction {
            cache: "metadata",
            reason: if expired { "expired" } else { "size" },
        })
        .inc();
}

//! Queue choices and automatic progress saves without queue contents.
use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::histogram::{Histogram, exponential_buckets};
use prometheus_client::registry::Unit;

use super::{Domain, Metrics};

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Operation {
    operation: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Update {
    operation: &'static str,
    result: &'static str,
}

pub(super) struct Music {
    updates: Family<Update, Counter>,
    duration: Family<Operation, Histogram>,
}

impl Music {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let updates = Family::default();
        registry.register(
            "music_sync",
            "Outcomes of music queue writes",
            updates.clone(),
        );
        let duration = Family::<Operation, Histogram>::new_with_constructor(|| {
            Histogram::new(exponential_buckets(0.001, 2.0, 15))
        });
        registry.register_with_unit(
            "music_sync",
            "Time spent saving the music queue",
            Unit::Seconds,
            duration.clone(),
        );
        Self { updates, duration }
    }
}

#[derive(Clone, Copy)]
pub enum MusicUpdate {
    Queue,
    Progress,
    App,
}

#[must_use]
pub struct MusicWrite<'a> {
    music: &'a Music,
    start: Instant,
    update: Update,
}

impl Metrics {
    pub fn music_sync(&self, source: MusicUpdate) -> MusicWrite<'_> {
        let operation = match source {
            MusicUpdate::Queue => "queue",
            MusicUpdate::Progress => "progress",
            MusicUpdate::App => "app",
        };
        MusicWrite {
            music: &self.http.music,
            start: Instant::now(),
            update: Update {
                operation,
                result: "failed",
            },
        }
    }
}

impl MusicWrite<'_> {
    pub fn accepted(mut self) {
        self.update.result = "accepted";
    }

    pub fn ignored(mut self) {
        self.update.result = "ignored";
    }
}

impl Drop for MusicWrite<'_> {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed().as_secs_f64();
        self.music.updates.get_or_create(&self.update).inc();
        self.music
            .duration
            .get_or_create(&Operation {
                operation: self.update.operation,
            })
            .observe(elapsed);
    }
}

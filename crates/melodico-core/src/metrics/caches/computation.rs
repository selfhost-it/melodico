//! Hold the build guard in the worker itself. A listener can go away while
//! the shared task continues to populate the cache.
use std::future::poll_fn;
use std::pin::pin;
use std::time::Instant;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{
    counter::Counter, family::Family, gauge::Gauge, histogram::Histogram,
};
use prometheus_client::registry::Unit;

use super::{Cache, Domain, Lookup, metrics};

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Kind {
    cache: &'static str,
}

pub(super) struct Computations {
    active: Family<Kind, Gauge>,
    waiting: Family<Kind, Gauge>,
    builds: Family<Lookup, Counter>,
    duration: Family<Kind, Histogram>,
    delay: Family<Kind, Histogram>,
}

impl Computations {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let active = Family::default();
        registry.register(
            "cache_builds_active",
            "Cache computations running",
            active.clone(),
        );
        let waiting = Family::default();
        registry.register(
            "cache_waiting",
            "Callers waiting for shared work",
            waiting.clone(),
        );
        let builds = Family::default();
        registry.register("cache_builds", "Cache computation outcomes", builds.clone());
        let duration = Family::<Kind, Histogram>::new_with_constructor(|| {
            Histogram::new(prometheus_client::metrics::histogram::exponential_buckets(
                0.1, 2.0, 15,
            ))
        });
        registry.register_with_unit(
            "cache_build",
            "Time computing reusable data",
            Unit::Seconds,
            duration.clone(),
        );
        let delay = Family::<Kind, Histogram>::new_with_constructor(|| {
            Histogram::new([
                0.025, 0.05, 0.1, 0.2, 0.4, 0.75, 1., 1.5, 2., 3., 5., 8., 15., 30., 60.,
            ])
        });
        registry.register_with_unit(
            "cache_wait",
            "Time queued for shared computations",
            Unit::Seconds,
            delay.clone(),
        );
        Self {
            active,
            waiting,
            builds,
            duration,
            delay,
        }
    }
}

pub enum Completion {
    Ok,
    Error,
    Timeout,
    Cancelled,
}

pub struct Build {
    kind: Kind,
    start: Instant,
    outcome: Completion,
}

impl Build {
    pub fn finish(mut self, result: Completion) {
        self.outcome = result;
    }
}

impl Drop for Build {
    fn drop(&mut self) {
        let metrics = &metrics().caches.computations;
        metrics.active.get_or_create(&self.kind).dec();
        metrics
            .duration
            .get_or_create(&self.kind)
            .observe(self.start.elapsed().as_secs_f64());
        let result = match self.outcome {
            Completion::Ok => "ok",
            Completion::Error => "error",
            Completion::Timeout => "timeout",
            Completion::Cancelled => "cancelled",
        };
        metrics
            .builds
            .get_or_create(&Lookup {
                cache: self.kind.cache,
                result,
            })
            .inc();
    }
}

struct Wait {
    kind: Kind,
    start: Instant,
}

impl Drop for Wait {
    fn drop(&mut self) {
        let metrics = &metrics().caches.computations;
        metrics.waiting.get_or_create(&self.kind).dec();
        metrics
            .delay
            .get_or_create(&self.kind)
            .observe(self.start.elapsed().as_secs_f64());
    }
}

impl Cache {
    pub fn build(self) -> Build {
        let kind = Kind { cache: self.name() };
        metrics()
            .caches
            .computations
            .active
            .get_or_create(&kind)
            .inc();
        Build {
            kind,
            start: Instant::now(),
            outcome: Completion::Cancelled,
        }
    }

    /// Immediate permits do not join the waiting population. Poll the
    /// original lock future without changing its queue position.
    pub async fn wait_for<T>(self, work: impl Future<Output = T>) -> T {
        let mut work = pin!(work);
        let mut waiting = None;
        poll_fn(|cx| {
            let poll = work.as_mut().poll(cx);
            if poll.is_pending() && waiting.is_none() {
                let kind = Kind { cache: self.name() };
                metrics()
                    .caches
                    .computations
                    .waiting
                    .get_or_create(&kind)
                    .inc();
                waiting = Some(Wait {
                    kind,
                    start: Instant::now(),
                });
            }
            poll
        })
        .await
    }
}

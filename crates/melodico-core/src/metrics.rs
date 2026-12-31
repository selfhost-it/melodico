//! Process-wide Prometheus metrics. The dedicated listener exposes the registry
//! only with `metrics.enabled`. See docs/metrics.md.

pub mod book_media;
pub mod book_progress;
pub mod bookmarks;
pub mod caches;
mod database;
pub mod delivery;
pub mod downloads;
pub mod encoder;
mod http;
mod library;
mod media;
mod process;
pub mod providers;
pub mod radio;
pub mod ranges;
mod registration;
pub mod slots;

use std::sync::LazyLock;

use registration::{Domain, Domains};

use crate::db::Db;

pub use database::Sql;
pub use http::{
    AuthChannel, AuthResult, Handler, HandlerEnd, MusicUpdate, MusicWrite, RateLimit, SseEnd,
    Subscription, SubsonicResult,
};
pub use library::{CollectionHistory, LibraryKind, ScanTimer};
pub use media::ActiveStream;

/// The content type of [`Metrics::render`].
pub const CONTENT_TYPE: &str = "application/openmetrics-text; version=1.0.0; charset=utf-8";

/// All domains share the historical prefix without adding labels to existing series.
pub struct Metrics {
    registry: Domains,
    encoders: encoder::Encoders,
    slots: slots::Slots,
    bookmarks: bookmarks::Bookmarks,
    book_progress: book_progress::Progress,
    book_media: book_media::Media,
    runtime: process::Runtime,
    http: http::Http,
    database: database::Database,
    audio: delivery::Audio,
    downloads: downloads::Downloads,
    ranges: ranges::Ranges,
    radio: radio::Radio,
    library: library::Library,
    media: media::Media,
    caches: caches::Caches,
    providers: providers::Providers,
}

/// Initialize at process entry so that the first scrape cannot move the start time.
pub fn metrics() -> &'static Metrics {
    static METRICS: LazyLock<Metrics> = LazyLock::new(Metrics::new);
    &METRICS
}

impl Metrics {
    fn new() -> Self {
        let mut registry = Domains::default();
        Self {
            runtime: process::register(&mut registry.domain()),
            http: http::Http::register(&mut registry.domain()),
            database: database::Database::register(&mut registry.domain()),
            audio: delivery::Audio::register(&mut registry.domain()),
            downloads: downloads::Downloads::register(&mut registry.domain()),
            ranges: ranges::Ranges::register(&mut registry.domain()),
            radio: radio::Radio::register(&mut registry.domain()),
            library: library::Library::register(&mut registry.domain()),
            media: media::Media::register(&mut registry.domain()),
            slots: slots::Slots::register(&mut registry.domain()),
            encoders: encoder::Encoders::register(&mut registry.domain()),
            book_media: book_media::Media::register(&mut registry.domain()),
            book_progress: book_progress::Progress::register(&mut registry.domain()),
            bookmarks: bookmarks::Bookmarks::register(&mut registry.domain()),
            caches: caches::Caches::register(&mut registry.domain()),
            providers: providers::Providers::register(&mut registry.domain()),
            registry,
        }
    }

    /// Encode the registry in `OpenMetrics` text format. Pool statistics are
    /// in memory. Rendering requires no SQL, file traversal or network I/O.
    pub fn render(&self, db: &Db) -> String {
        self.database.refresh(db);
        self.registry.render()
    }
}

#[cfg(test)]
mod tests;

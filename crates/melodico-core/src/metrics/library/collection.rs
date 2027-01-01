use std::collections::HashMap;
use std::io::ErrorKind;
use std::time::Duration;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{counter::Counter, family::Family, gauge::Gauge};
use prometheus_client::registry::Unit;
use tokio_util::sync::CancellationToken;

use super::{Domain, LibraryKind};
use crate::db::Db;
use crate::metrics::metrics;

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Root {
    library: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Category {
    library: &'static str,
    kind: &'static str,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct Outcome {
    library: &'static str,
    result: &'static str,
}

#[derive(Default)]
pub(super) struct Collection {
    pending: Family<Category, Gauge>,
    conflicts: Family<Category, Gauge>,
    oldest: Family<Root, Gauge>,
    writes: Family<Outcome, Counter>,
}

impl Collection {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let collection = Self::default();
        registry.register(
            "collection_pending",
            "Queued portable saves",
            collection.pending.clone(),
        );
        registry.register(
            "collection_conflicts",
            "Conflicting portable saves",
            collection.conflicts.clone(),
        );
        registry.register_with_unit(
            "collection_oldest_pending_timestamp",
            "First observation of oldest outstanding save since the Unix epoch",
            Unit::Seconds,
            collection.oldest.clone(),
        );
        registry.register(
            "collection_writes",
            "Portable file publication attempts",
            collection.writes.clone(),
        );
        collection
    }
}

impl LibraryKind {
    pub fn collection_write(self, error: Option<&std::io::Error>) {
        let result = match error.map(std::io::Error::kind) {
            None => "ok",
            Some(ErrorKind::AlreadyExists) => "conflict",
            Some(ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) => "read_only",
            _ => "error",
        };
        metrics()
            .library
            .collection
            .writes
            .get_or_create(&Outcome {
                library: self.label(),
                result,
            })
            .inc();
    }
}

/// Keep only the first observation of each outstanding database slot. The keys
/// remain in memory and disappear at the first successful sample after repair.
#[derive(Default)]
pub struct CollectionHistory {
    seen: HashMap<(&'static str, String), i64>,
}

const KINDS: [&str; 4] = ["metadata", "artwork", "lyrics", "other"];

impl CollectionHistory {
    /// Start with the same published save views as the administrative counters.
    pub async fn monitor(db: Db, stopping: CancellationToken) {
        let mut history = Self::default();
        let _ = history.refresh(&db).await;
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    () = stopping.cancelled() => return,
                    () = tokio::time::sleep(Duration::from_secs(300)) => {
                        let _ = history.refresh(&db).await;
                    }
                }
            }
        });
    }

    /// Take one read snapshot across both libraries without changing any notification.
    pub async fn refresh(&mut self, db: &Db) -> sqlx::Result<()> {
        let rows = sqlx::query_as::<_, (bool, String, bool, Option<i64>)>(
            "WITH saves(books,slot,pending,conflict) AS (
                SELECT 0,slot,pending,conflict FROM music_save_status WHERE pending OR conflict
                UNION ALL
                SELECT 1,slot,pending,conflict FROM book_save_status WHERE pending OR conflict
            ), issues AS (
                SELECT library,slot,detected_at,substr(slot,10) AS transfer
                FROM sync_issues WHERE resolved_at IS NULL
            ), normalized AS (
                SELECT library,detected_at,CASE
                    WHEN slot GLOB 'shared_profile:*' THEN 'artist_metadata:'||substr(slot,16)
                    WHEN slot GLOB 'shared_photo:*' THEN 'artist_photos:'||substr(slot,14)
                    WHEN slot GLOB 'legacy_artist:*' THEN 'legacy-profile:'||substr(slot,15)
                    WHEN slot GLOB 'artist_photo:*' THEN 'portrait:'||substr(slot,14)
                    WHEN slot GLOB 'transfer:*:*:*' THEN
                        CASE WHEN substr(transfer,instr(transfer,':')+1) GLOB 'portrait:*'
                             THEN 'portrait:'||substr(transfer,1,instr(transfer,':')-1)
                             ELSE substr(transfer,instr(transfer,':')+1) END
                    ELSE slot END AS target
                FROM issues
            ), first_seen AS (
                SELECT library,target,min(detected_at) AS detected_at
                FROM normalized GROUP BY library,target
            )
            SELECT books,s.slot,s.conflict,i.detected_at FROM saves s
            LEFT JOIN first_seen i ON i.target=s.slot
            AND i.library=CASE WHEN books THEN 'audiobooks' ELSE 'music' END",
        )
        .fetch_all(db.read())
        .await?;
        let mut counts = [[[0_i64; 2]; 4]; 2];
        let mut oldest = [None::<i64>; 2];
        let mut seen = HashMap::new();
        let now = jiff::Timestamp::now().as_second();
        for (books, slot, conflict, detected) in rows {
            let item = match slot.split_once(':').map(|(kind, _)| kind) {
                Some("metadata" | "artist_metadata" | "legacy-profile") => 0,
                Some("cover" | "portrait" | "artist_photos") => 1,
                Some("lyrics") => 2,
                _ => 3,
            };
            let index = usize::from(books);
            counts[index][item][usize::from(conflict)] += 1;
            if !conflict {
                let key = (if books { "audiobook" } else { "music" }, slot);
                let first = self
                    .seen
                    .get(&key)
                    .copied()
                    .unwrap_or(now)
                    .min(detected.unwrap_or(now));
                seen.insert(key, first);
                oldest[index] = Some(oldest[index].unwrap_or(first).min(first));
            }
        }
        self.seen = seen;
        let collection = &metrics().library.collection;
        for (index, library) in ["music", "audiobook"].into_iter().enumerate() {
            for (kind, [pending, conflicts]) in KINDS.into_iter().zip(counts[index]) {
                if library == "audiobook" && kind == "lyrics" {
                    continue;
                }
                let label = Category { library, kind };
                collection.pending.get_or_create(&label).set(pending);
                collection.conflicts.get_or_create(&label).set(conflicts);
            }
            let root = Root { library };
            if let Some(first) = oldest[index] {
                collection.oldest.get_or_create(&root).set(first);
            } else {
                collection.oldest.remove(&root);
            }
        }
        Ok(())
    }
}

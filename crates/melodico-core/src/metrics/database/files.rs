use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::{counter::Counter, family::Family, gauge::Gauge};
use prometheus_client::registry::Unit;
use tokio_util::sync::CancellationToken;

use super::Domain;
use crate::db::FILE;
use crate::metrics::Metrics;

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct File {
    file: &'static str,
}

#[derive(Default)]
pub(super) struct Files {
    size: Family<File, Gauge>,
    last_success: Gauge,
    errors: Family<File, Counter>,
}

impl Files {
    pub(super) fn register(registry: &mut Domain<'_>) -> Self {
        let files = Self::default();
        registry.register_with_unit(
            "database_file",
            "Last observed logical SQLite file size",
            Unit::Bytes,
            files.size.clone(),
        );
        registry.register_with_unit(
            "database_size_last_success_timestamp",
            "Last complete size sample since the Unix epoch",
            Unit::Seconds,
            files.last_success.clone(),
        );
        registry.register(
            "database_size_errors",
            "SQLite file size inspection failures",
            files.errors.clone(),
        );
        files
    }
}

impl Metrics {
    /// Start one low-frequency metadata sampler alongside the metrics listener.
    pub fn monitor_files(&'static self, dir: PathBuf, stopping: CancellationToken) {
        tokio::spawn(async move {
            loop {
                self.sample_database_files(&dir).await;
                self.inventory(&dir.join("backups")).await;
                tokio::select! {
                    () = stopping.cancelled() => return,
                    () = tokio::time::sleep(Duration::from_secs(60)) => {}
                }
            }
        });
    }

    /// Keep each last valid length on failure. Only optional sidecars may be absent.
    pub async fn sample_database_files(&self, dir: &Path) {
        let files = &self.database.files;
        let mut complete = true;
        for (file, suffix) in [("db", ""), ("wal", "-wal"), ("shm", "-shm")] {
            let label = File { file };
            let size = match tokio::fs::metadata(dir.join(format!("{FILE}{suffix}"))).await {
                Ok(info) if info.is_file() => i64::try_from(info.len()).unwrap_or(i64::MAX),
                Err(e) if file != "db" && e.kind() == ErrorKind::NotFound => 0,
                _ => {
                    files.errors.get_or_create(&label).inc();
                    if file == "db" {
                        return;
                    }
                    complete = false;
                    continue;
                }
            };
            files.size.get_or_create(&label).set(size);
        }
        if complete {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            files
                .last_success
                .set(i64::try_from(now.as_secs()).unwrap_or(i64::MAX));
        }
    }
}

#[cfg(test)]
mod tests;

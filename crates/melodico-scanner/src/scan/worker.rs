use super::ScanError;
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::num::NonZero;
use std::sync::OnceLock;

/// Runs `work` off the async threads, on the scan's worker pool.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ScanError> {
    blocking_in(pool(), work).await
}

/// Runs `work` off the async threads, on `pool`.
pub(crate) async fn blocking_in<T: Send + 'static>(
    pool: &'static ThreadPool,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ScanError> {
    tokio::task::spawn_blocking(|| pool.install(work))
        .await
        .map_err(|e| ScanError::Worker(e.to_string()))
}

/// The worker threads of scans: two per core, at most 8, since they mostly wait for the disk (a NAS).
fn pool() -> &'static ThreadPool {
    static POOL: OnceLock<ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(2, NonZero::get);
        ThreadPoolBuilder::new()
            .num_threads((2 * cores).min(8))
            .thread_name(|n| format!("scan-{n}"))
            .build()
            .expect("the scan threads start")
    })
}

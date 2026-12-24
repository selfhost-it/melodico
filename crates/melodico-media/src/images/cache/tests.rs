use std::fs;
use std::io::{self, Cursor};
use std::sync::{Arc, Barrier, atomic::Ordering, mpsc};
use std::time::Duration;

use image::{ImageFormat, RgbImage};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::Cache;
use crate::images::{Error, Format, Images, MISSES_AT_ONCE};

const LIMIT: Duration = Duration::from_secs(10);

fn png() -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    RgbImage::new(8, 8)
        .write_to(&mut out, ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

type Request = JoinHandle<Result<Vec<u8>, Error>>;

fn request(
    images: &Arc<Images>,
    load: impl FnOnce() -> io::Result<Vec<u8>> + Send + 'static,
) -> Request {
    let images = images.clone();
    tokio::spawn(async move { images.get("ab", 64, Format::WebP, load).await })
}

// Hold a producer at a known point until the other requests have missed and queued.
async fn wait_for(images: &Images, requests: usize) {
    timeout(LIMIT, async {
        loop {
            let count = images
                .cache
                .writers
                .lock()
                .unwrap()
                .get("ab-64.webp")
                .map_or(0, |queue| queue.users);
            if count == requests {
                return;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

async fn blocked(images: &Arc<Images>, fail: bool) -> (Request, mpsc::Sender<()>) {
    let (start, started) = oneshot::channel();
    let (gate, wait) = mpsc::channel();
    let producer = request(images, move || {
        start.send(()).unwrap();
        wait.recv_timeout(LIMIT).unwrap();
        if fail {
            Err(io::Error::other("source unavailable"))
        } else {
            Ok(png())
        }
    });
    timeout(LIMIT, started).await.unwrap().unwrap();
    (producer, gate)
}

#[tokio::test]
async fn the_blocking_worker_keeps_the_key_after_disconnect() {
    let data = tempfile::tempdir().unwrap();
    let images = Arc::new(Images::new(data.path(), 1 << 20));
    let (first, gate) = blocked(&images, false).await;
    first.abort();
    assert!(first.await.unwrap_err().is_cancelled());
    let others = [(); 3].map(|()| request(&images, || panic!("duplicate load")));
    wait_for(&images, 4).await;
    assert_eq!(images.misses.available_permits(), MISSES_AT_ONCE - 1);
    // Different formats and sizes of the same source need independent turns.
    for (size, format) in [(64, Format::Jpeg), (128, Format::WebP)] {
        let other = images.get("ab", size, format, || Ok(png()));
        timeout(LIMIT, other).await.unwrap().unwrap();
    }
    gate.send(()).unwrap();
    for other in others {
        let bytes = timeout(LIMIT, other).await.unwrap().unwrap().unwrap();
        assert_eq!(images.cache.read("ab-64.webp").unwrap(), bytes);
    }
    assert!(images.cache.writers.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_failed_producer_wakes_a_waiter_to_retry() {
    let data = tempfile::tempdir().unwrap();
    let images = Arc::new(Images::new(data.path(), 1 << 20));
    let (first, gate) = blocked(&images, true).await;
    let retry = request(&images, || Ok(png()));
    wait_for(&images, 2).await;
    gate.send(()).unwrap();
    assert!(matches!(first.await.unwrap(), Err(Error::Source(_))));
    let bytes = timeout(LIMIT, retry).await.unwrap().unwrap().unwrap();
    assert_eq!(images.cache_size(), bytes.len() as u64);
    assert!(images.cache.writers.lock().unwrap().is_empty());
}

#[tokio::test]
async fn cancellation_before_a_permit_releases_the_key_and_tiny_caches_can_retry() {
    let data = tempfile::tempdir().unwrap();
    let images = Arc::new(Images::new(data.path(), 1));
    let permits = images
        .misses
        .acquire_many(u32::try_from(MISSES_AT_ONCE).unwrap())
        .await
        .unwrap();
    let first = request(&images, || panic!("cancelled load"));
    wait_for(&images, 1).await;
    let second = request(&images, || Ok(png()));
    wait_for(&images, 2).await;
    first.abort();
    assert!(first.await.unwrap_err().is_cancelled());
    drop(permits);
    let bytes = timeout(LIMIT, second).await.unwrap().unwrap().unwrap();
    assert_eq!(images.cache_size(), 0);
    assert!(!images.cache.dir.join("ab-64.webp").exists());
    assert_eq!(
        request(&images, || Ok(png())).await.unwrap().unwrap(),
        bytes
    );
    assert!(images.cache.writers.lock().unwrap().is_empty());
}

#[tokio::test]
async fn cancelling_a_queued_request_preserves_the_next_turn() {
    let data = tempfile::tempdir().unwrap();
    let images = Arc::new(Images::new(data.path(), 1 << 20));
    let (first, gate) = blocked(&images, true).await;
    let cancelled = request(&images, || panic!("cancelled load"));
    wait_for(&images, 2).await;
    let retry = request(&images, || Ok(png()));
    wait_for(&images, 3).await;
    cancelled.abort();
    assert!(cancelled.await.unwrap_err().is_cancelled());
    wait_for(&images, 2).await;
    gate.send(()).unwrap();
    assert!(matches!(first.await.unwrap(), Err(Error::Source(_))));
    timeout(LIMIT, retry).await.unwrap().unwrap().unwrap();
    assert!(images.cache.writers.lock().unwrap().is_empty());
}

#[tokio::test]
async fn repeated_failures_or_immediate_evictions_cost_two_reads_per_request() {
    const REQUESTS: usize = 100;
    let mut reads = Vec::new();
    for fail in [true, false] {
        let data = tempfile::tempdir().unwrap();
        let images = Arc::new(Images::new(data.path(), 1));
        let (first, gate) = blocked(&images, fail).await;
        let mut requests = vec![first];
        for id in 1..REQUESTS {
            requests.push(request(&images, move || {
                if fail {
                    Err(io::Error::other(format!("failed loader {id}")))
                } else {
                    Ok(png())
                }
            }));
        }
        wait_for(&images, REQUESTS).await;
        gate.send(()).unwrap();
        for (id, task) in requests.into_iter().enumerate() {
            let result = timeout(LIMIT, task).await.unwrap().unwrap();
            if fail {
                let Err(Error::Source(error)) = result else {
                    panic!("expected a source error")
                };
                if id > 0 {
                    assert_eq!(error.to_string(), format!("failed loader {id}"));
                }
            } else {
                assert_eq!(
                    image::guess_format(&result.unwrap()).unwrap(),
                    ImageFormat::WebP
                );
            }
        }
        reads.push(images.cache.reads.load(Ordering::Relaxed));
        assert_eq!(images.cache_size(), 0);
        assert!(images.cache.writers.lock().unwrap().is_empty());
    }
    // One initial miss and one recheck per turn, regardless of earlier attempts.
    assert_eq!(reads, [2 * REQUESTS as u64; 2]);
}

#[test]
fn replacements_count_only_the_final_file() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().to_owned(), 1 << 30);
    let gate = Barrier::new(4);
    let body = vec![5; 65536];
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                assert!(cache.read("ab-256.jpg").is_none());
                gate.wait();
                cache.store("ab-256.jpg", &body);
            });
        }
    });
    assert_eq!(cache.size(), 65536);
    cache.store("ab-256.jpg", &[2; 1024]);
    assert_eq!(cache.size(), 1024);
    assert_eq!(cache.read("ab-256.jpg").unwrap(), [2; 1024]);
}

#[test]
fn concurrent_publication_and_eviction_count_each_file_once() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().to_owned(), 1000);
    for id in 0..33 {
        cache.store(&id.to_string(), &[1; 30]);
    }
    let gate = Barrier::new(4);
    for round in 0..20 {
        std::thread::scope(|s| {
            for id in 0..4 {
                let name = format!("{round}-{id}");
                let (cache, gate) = (&cache, &gate);
                s.spawn(move || {
                    gate.wait();
                    cache.store(&name, &[1; 30]);
                });
            }
        });
        // The first writer evicts to 900. The next three add 90 bytes without evicting.
        let bytes: u64 = fs::read_dir(dir.path())
            .unwrap()
            .map(|file| file.unwrap().metadata().unwrap().len())
            .sum();
        assert_eq!(bytes, 990);
        assert_eq!(cache.size(), bytes);
    }
}

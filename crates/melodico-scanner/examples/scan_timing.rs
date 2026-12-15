//! The time and peak memory of a first scan into a new database, then of a second scan with
//! nothing changed:
//!
//!     cargo run --release -p melodico-scanner --example scan_timing -- ~/perf100k
//!     cargo run --release -p melodico-scanner --example scan_timing --target aarch64-unknown-linux-gnu -- ~/perf100k
//!
//! The second runs an aarch64 build under qemu-user in the dev shell.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use melodico_core::db::Db;
use melodico_core::events::Events;

#[tokio::main]
async fn main() {
    let music: PathBuf = std::env::args_os()
        .nth(1)
        .expect("usage: scan_timing <music_dir>")
        .into();
    let data = tempfile::tempdir().unwrap();
    let (done, peaks) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(Mutex::new([0_u64; 2])),
    );
    let sampler = std::thread::spawn({
        let (done, peaks) = (done.clone(), peaks.clone());
        move || {
            while !done.load(Ordering::Relaxed) {
                let mut peaks = peaks.lock().unwrap();
                let mapped = status_kib("RssFile:") + status_kib("RssShmem:");
                for (peak, now) in peaks.iter_mut().zip([status_kib("RssAnon:"), mapped]) {
                    *peak = (*peak).max(now);
                }
                drop(peaks);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    });
    let db = Db::open(data.path()).await.unwrap();
    let events = Events::default();
    for run in ["first", "second"] {
        let start = Instant::now();
        let report = melodico_scanner::scan(&db, &events, &music).await.unwrap();
        println!(
            "{}: {run} scan {:.1} s, {report:?}",
            std::env::consts::ARCH,
            start.elapsed().as_secs_f64()
        );
    }
    let size: u64 = std::fs::read_dir(data.path())
        .unwrap()
        .filter_map(|e| e.ok()?.metadata().ok())
        .map(|m| m.len())
        .sum();
    println!("database and WAL: {} KiB", size / 1024);
    done.store(true, Ordering::Relaxed);
    sampler.join().unwrap();
    let [anon, mapped] = *peaks.lock().unwrap();
    println!(
        "peak memory: VmHWM {} KiB; sampled every 10 ms: heap and stacks (RssAnon) {anon} KiB, \
         files mapped (RssFile + RssShmem: the binary, and the database if mmap_size allows) {mapped} KiB",
        status_kib("VmHWM:")
    );
    db.close().await;
}

/// The value in KiB of `field` in /proc/self/status, 0 if missing.
fn status_kib(field: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix(field))
        .and_then(|v| v.split_whitespace().next()?.parse().ok())
        .unwrap_or(0)
}

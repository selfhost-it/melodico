//! Process counters for the isolated Linux profiles. Run one test at a time.

use std::fs;
use std::time::{Duration, Instant};

fn field(file: &str, name: &str) -> u64 {
    fs::read_to_string(file)
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix(name))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

fn cpu_ticks() -> u64 {
    let stat = fs::read_to_string("/proc/self/stat").unwrap();
    // Field 3 follows the process name. Fields 14 and 15 are user and system ticks.
    stat.rsplit_once(')')
        .unwrap()
        .1
        .split_whitespace()
        .skip(11)
        .take(2)
        .map(|s| s.parse::<u64>().unwrap())
        .sum()
}

pub(super) struct Phase {
    start: Instant,
    rss: u64,
    cpu: u64,
    read: u64,
}

impl Phase {
    pub(super) fn start() -> Self {
        fs::write("/proc/self/clear_refs", "5").unwrap();
        Self {
            rss: field("/proc/self/status", "VmRSS:"),
            cpu: cpu_ticks(),
            read: field("/proc/self/io", "rchar:"),
            start: Instant::now(),
        }
    }

    pub(super) fn report(self, name: &str) {
        let us = self.start.elapsed().as_micros();
        let read = field("/proc/self/io", "rchar:") - self.read;
        let ticks = cpu_ticks() - self.cpu;
        let peak = field("/proc/self/status", "VmHWM:");
        let end = field("/proc/self/status", "VmRSS:");
        println!(
            "phase={name} wall_us={us} cpu_ticks={ticks} rchar={read} start_kib={} peak_kib={peak} end_kib={end}",
            self.rss
        );
    }
}

pub(super) async fn idle() {
    tokio::time::sleep(Duration::from_secs(1)).await;
    println!("idle_kib={}", field("/proc/self/status", "VmRSS:"));
}

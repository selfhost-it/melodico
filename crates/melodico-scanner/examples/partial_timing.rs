//! Linux, perf100k. Compare complete scans and the watcher jobs for one and eight albums.
//! `cargo run --release -p melodico-scanner --example partial_timing -- ~/perf100k`

use std::path::PathBuf;
use std::time::{Duration, Instant};

use melodico_core::db::Db;
use melodico_core::events::Events;
use melodico_core::jobs::{Jobs, Trigger};
use melodico_scanner::{KIND, job};
use serde_json::json;

#[tokio::main]
async fn main() {
    let music = PathBuf::from(std::env::args_os().nth(1).expect("path to perf100k"));
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    let events = Events::default();
    let work = job::job(db.clone(), events.clone(), Some(music));
    let jobs = Jobs::new(db.clone(), events.clone(), [(KIND, work)])
        .await
        .unwrap();
    for label in ["first", "second"] {
        measure(&db, &jobs, &events, label, &[], 100_000, 0).await;
    }
    let albums: Vec<(String, usize)> = sqlx::query_as::<_, (String, i64)>(
        "SELECT f.path, a.track_count FROM folders f JOIN albums a ON a.folder_id = f.id
         ORDER BY f.path LIMIT 8",
    )
    .fetch_all(db.read())
    .await
    .unwrap()
    .into_iter()
    .map(|(path, tracks)| (path, usize::try_from(tracks).unwrap()))
    .collect();
    for n in [1, 8] {
        let folders: Vec<_> = albums[..n].iter().map(|(path, _)| path.as_str()).collect();
        let files = albums[..n].iter().map(|(_, tracks)| tracks).sum();
        measure(&db, &jobs, &events, "unchanged", &folders, files, 0).await;
        // Simulate one changed file per album. Only the temporary database changes.
        for folder in &folders {
            sqlx::query(
                "UPDATE tracks SET file_mtime = -1 WHERE id =
                    (SELECT min(t.id) FROM tracks t JOIN folders f ON t.folder_id = f.id
                     WHERE f.path = ?)",
            )
            .bind(folder)
            .execute(db.write())
            .await
            .unwrap();
        }
        measure(&db, &jobs, &events, "changed", &folders, files, n).await;
    }
    db.close().await;
}

async fn measure(
    db: &Db,
    jobs: &Jobs,
    bus: &Events,
    label: &str,
    folders: &[&str],
    files: usize,
    changed: usize,
) {
    let n = folders.len();
    let mut events = bus.subscribe();
    std::fs::write("/proc/self/clear_refs", b"5").unwrap();
    let before = io();
    let start = Instant::now();
    let id = if n == 0 {
        jobs.start(KIND, Trigger::Schedule).await
    } else {
        jobs.start_with(KIND, Trigger::Watcher, json!({"folders": folders}))
            .await
    }
    .unwrap();
    loop {
        let event = events.recv().await.unwrap();
        if event.name == "job.finished" {
            break;
        }
    }
    let elapsed = start.elapsed().as_micros();
    let after = io();
    let peak = status("VmHWM:");
    let run = job::state(db).await.unwrap().last.unwrap();
    assert_eq!(run.id, id);
    assert_eq!(run.state, "done");
    assert_eq!(run.counters["files"], files);
    assert_eq!(
        run.counters["tracks_added"],
        if label == "first" { files } else { 0 }
    );
    assert_eq!(run.counters["tracks_changed"], changed);
    tokio::time::sleep(Duration::from_secs(1)).await;
    println!(
        "{label} {n} folders {files} files {elapsed} us peak {peak} KiB idle {} KiB syscr {} rchar {} read_bytes {} write_bytes {}",
        status("VmRSS:"),
        after[0] - before[0],
        after[1] - before[1],
        after[2] - before[2],
        after[3] - before[3]
    );
}

fn status(field: &str) -> u64 {
    value(
        &std::fs::read_to_string("/proc/self/status").unwrap(),
        field,
    )
}

fn io() -> [u64; 4] {
    let io = std::fs::read_to_string("/proc/self/io").unwrap();
    ["syscr:", "rchar:", "read_bytes:", "write_bytes:"].map(|field| value(&io, field))
}

fn value(text: &str, field: &str) -> u64 {
    text.lines()
        .find_map(|line| line.strip_prefix(field))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

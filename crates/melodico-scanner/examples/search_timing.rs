//! The time of a search on a scanned library. The first run scans a music folder into a new
//! database in `data_dir` and gives a user plays on every tenth track; every run then times 500
//! searches of 1 to 8 characters, on each kind and on every kind:
//!
//!     cargo run --release -p melodico-scanner --example search_timing -- ~/perf100k ~/search-data
//!
//! It prints the timings.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use melodico_core::db::Db;
use melodico_core::events::Events;
use melodico_core::search::{self, Kind};

#[tokio::main]
async fn main() {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let usage = "usage: search_timing <music_dir> <data_dir>";
    let (music, data) = (args.next().expect(usage), args.next().expect(usage));
    let new = !data.join("melodico.db").exists();
    std::fs::create_dir_all(&data).unwrap();
    let db = Db::open(&data).await.unwrap();
    if new {
        let start = Instant::now();
        let report = melodico_scanner::scan(&db, &Events::default(), &music)
            .await
            .unwrap();
        println!("scan {:.1} s, {report:?}", start.elapsed().as_secs_f64());
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name) VALUES (1, 'anna', 'Anna');
             INSERT INTO plays (user_id, track_id, played_at, source)
             SELECT 1, id, 0, 'web' FROM tracks WHERE id % 10 = 0;",
        )
        .execute(db.write())
        .await
        .unwrap();
    }
    // Queries from the names of the library: 1 to 8 characters from the start or the middle.
    let names: Vec<String> =
        sqlx::query_scalar("SELECT text FROM search_items ORDER BY id % 997, id LIMIT 500")
            .fetch_all(db.read())
            .await
            .unwrap();
    let queries: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let chars: Vec<char> = name.chars().collect();
            let len = 1 + i % 8;
            let from = if i % 2 == 0 {
                0
            } else {
                chars.len().saturating_sub(len) / 2
            };
            chars.iter().skip(from).take(len).collect()
        })
        .collect();
    let kinds = [Kind::Album, Kind::Artist, Kind::Track];
    for (label, kinds) in kinds
        .iter()
        .map(|k| (k.as_str(), std::slice::from_ref(k)))
        .chain([("every kind", &Kind::ALL[..])])
    {
        let mut times = Vec::new();
        for query in &queries {
            let start = Instant::now();
            search::find(&db, 1, query, kinds, 10).await.unwrap();
            times.push((start.elapsed(), query));
        }
        times.sort();
        let at = |p: usize| times[(times.len() * p / 100).min(times.len() - 1)].0;
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let (max, slowest) = times[times.len() - 1];
        println!(
            "{label}: {} searches, median {:.1} ms, P95 {:.1} ms, max {:.1} ms ({slowest:?})",
            times.len(),
            ms(at(50)),
            ms(at(95)),
            ms(max),
        );
    }
    db.close().await;
}

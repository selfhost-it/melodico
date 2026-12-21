//! The time of the Home with a million plays. Writes a synthetic library straight into a new
//! database in a temporary directory: 100,000 tracks in 8,000 albums of 800 artists, 20 genres, 4 playlists,
//! 1,000,000 plays of one user, one every 240 seconds (the length of each track: a user who never
//! stops listening, 21,000 plays in the 8 weeks of the heat map, over 7 years in all). Then times 1,000
//! Homes of that user, in four time zones in turn, each at 23:30 local time on Sunday 31 May 2026: the
//! month and the week have their widest ranges, 31 days of plays and 7 days against the 7 before.
//!
//!     cargo run --release -p melodico-core --example home_timing [seconds between plays]
//!
//! It prints the timings.

use std::time::{Duration, Instant};

use jiff::civil::date;

use melodico_core::db::Db;
use melodico_core::home::{self, Clock, Sections};

const LIBRARY: &str = "
INSERT INTO users (id, username, display_name) VALUES (1, 'anna', 'Anna');
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 800)
INSERT INTO artists (id, name, sort_name, name_norm)
    SELECT i, 'Artist ' || i, 'artist ' || i, 'artist ' || i FROM n;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 8000)
INSERT INTO folders (id, path, name, mtime) SELECT i, 'Folder ' || i, 'Folder ' || i, 0 FROM n;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 8000)
INSERT INTO albums (id, folder_id, title, sort_title, album_artist_id, added_at)
    SELECT i, i, 'Album ' || i, 'album ' || i, 1 + i % 800, i FROM n;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 100000)
INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint, track_no,
                    title, sort_title, duration_ms, codec, container, is_lossless, is_hires)
    SELECT i, 1 + (i - 1) % 8000, 1 + (i - 1) % 8000, 'track ' || i, 1000, 0, 'fp' || i,
           1 + (i - 1) / 8000, 'Track ' || i, 'track ' || i, 240000, 'flac', 'flac', 1, 0 FROM n;
INSERT INTO track_artists (track_id, artist_id, role, position)
    SELECT t.id, 1 + t.album_id % 800, 'primary', 0 FROM tracks AS t;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20)
INSERT INTO genres (id, name, name_norm)
    SELECT i, 'Genre ' || i, 'genre ' || i FROM n;
INSERT INTO track_genres (track_id, genre_id, position)
    SELECT id, 1 + (album_id - 1) % 20, 0 FROM tracks;
UPDATE albums SET genre_primary_id = 1 + (id - 1) % 20,
    added_at = unixepoch('2026-05-30') + id, track_count = (SELECT count(*) FROM tracks AS t WHERE t.album_id = albums.id);
INSERT INTO playlists (owner_id, name) VALUES (1, 'One'), (1, 'Two'), (1, 'Three'), (1, 'Four');
";

#[tokio::main]
async fn main() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    let zones = ["Europe/Rome", "UTC", "America/New_York", "Asia/Kolkata"];
    let now_in = |zone: &str| {
        let at = date(2026, 5, 31).at(23, 30, 0, 0).in_tz(zone).unwrap();
        at.timestamp().as_second()
    };
    // The plays run up to the latest of the four times, so no zone sees fewer than its own range.
    let now = zones.iter().map(|zone| now_in(zone)).max().unwrap();
    let every: i64 = std::env::args().nth(1).map_or(240, |s| s.parse().unwrap());
    let start = Instant::now();
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1000000)
         INSERT INTO plays (user_id, track_id, played_at, listened_ms, source)
             SELECT 1, 1 + (i * 7919) % 100000, ?1 - i * ?2, 180000, 'web' FROM n",
    )
    .bind(now)
    .bind(every)
    .execute(db.write())
    .await
    .unwrap();
    println!(
        "library and plays written in {:.1} s",
        start.elapsed().as_secs_f64()
    );
    let sections = Sections {
        music: true,
        radio: true,
    };
    let clock = Clock::new(zones[0], now_in(zones[0])).unwrap();
    let first = home::home(&db, 1, &clock, sections).await.unwrap();
    assert_eq!(first.genres_of_month.genres.len(), 5);
    assert_eq!(
        first.recently_added.len(),
        usize::try_from(home::ADDED).unwrap()
    );
    println!(
        "week {} ms, peak {:?}, album of the month {:?}",
        first.week.listened_ms,
        first.rhythm.peak,
        first.album_of_month.map(|a| (a.album.id, a.plays))
    );
    let mut times = Vec::new();
    for zone in zones.iter().cycle().take(1000) {
        let clock = Clock::new(zone, now_in(zone)).unwrap();
        let start = Instant::now();
        home::home(&db, 1, &clock, sections).await.unwrap();
        times.push(start.elapsed());
    }
    times.sort();
    let at = |p: usize| times[(times.len() * p / 100).min(times.len() - 1)];
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    println!(
        "{} homes: median {:.1} ms, P95 {:.1} ms, max {:.1} ms",
        times.len(),
        ms(at(50)),
        ms(at(95)),
        ms(times[times.len() - 1])
    );
}

//! The memory of an update stays near that of one page: a synthetic catalog of 50,000 stations,
//! in pages of `PAGE_SIZE` (1,000 stations, about 1 MB of JSON), with the peak RSS of the process
//! measured (Linux).

mod common;

use std::fmt::Write;
use std::sync::Arc;

use axum::http::StatusCode;
use common::radio::{catalog, fake_radio_browser, run_job};
use melodico_core::db::testing::temp_db;
use melodico_providers::radio_browser::catalog::PAGE_SIZE;

const STATIONS: usize = 50_000;
/// The most the peak RSS may grow during the update: about 1.5 times what it grows, 18 MiB.
const LIMIT_MIB: u64 = 28;

/// The peak RSS of the process since it was last reset, in KiB.
fn peak_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// Stations `from..to` of the synthetic catalog, as radio-browser writes them.
fn stations(from: usize, to: usize) -> String {
    const COUNTRIES: [(&str, &str, &str); 4] = [
        ("IT", "Italy", "Lombardia"),
        ("DE", "Germany", "Bayern"),
        ("US", "The United States Of America", ""),
        ("BR", "Brazil", "São Paulo"),
    ];
    let mut out = String::from("[");
    for i in from..to {
        let (code, country, state) = COUNTRIES[i % COUNTRIES.len()];
        let geo = if i % 3 == 0 {
            "null, \"geo_long\": null".to_owned()
        } else {
            let half = |n: usize| f64::from(u32::try_from(n).unwrap()) / 2.0;
            format!("{}, \"geo_long\": {}", half(i % 90), half(i % 180))
        };
        if i > from {
            out.push(',');
        }
        write!(
            out,
            r#"{{"changeuuid": "c{i}", "stationuuid": "00000000-0000-4000-8000-{i:012}",
               "name": "Synthetic radio {i}", "url": "http://stream.example/{i}.mp3",
               "url_resolved": "http://stream.example/{i}.mp3",
               "homepage": "https://radio.example/{i}", "favicon": "https://radio.example/{i}.png",
               "tags": "pop,rock,news", "country": "{country}", "countrycode": "{code}",
               "iso_3166_2": "", "state": "{state}", "language": "italian", "languagecodes": "it",
               "votes": {i}, "codec": "MP3", "bitrate": 128, "hls": {hls}, "lastcheckok": 1,
               "clickcount": 3, "clicktrend": 0, "ssl_error": 0, "geo_lat": {geo},
               "geo_distance": null, "has_extended_info": false}}"#,
            hls = u8::from(i % 50 == 0),
        )
        .unwrap();
    }
    out.push(']');
    out
}

#[tokio::test]
async fn an_update_of_50k_stations_stays_within_its_memory() {
    let (dir, db) = temp_db().await;
    let server = fake_radio_browser(Arc::new(|offset, limit| {
        let end = (offset + limit).min(STATIONS);
        (StatusCode::OK, stations(offset.min(end), end))
    }))
    .await;
    // The peak starts again from the memory in use now.
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
    let before = peak_kib();
    let (state, error) = run_job(&db, dir.path(), server, PAGE_SIZE).await;
    let grown = peak_kib() - before;
    assert_eq!((state.as_str(), error), ("done", None));
    assert_eq!(catalog(&db).await.len(), STATIONS - STATIONS / 50);
    eprintln!(
        "50,000 stations in pages of {PAGE_SIZE}: peak RSS grew by {} MiB",
        grown / 1024
    );
    assert!(grown < LIMIT_MIB * 1024, "peak RSS grew by {grown} KiB");
}

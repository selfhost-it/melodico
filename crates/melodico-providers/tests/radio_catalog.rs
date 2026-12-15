//! The job `radio_catalog` on pages of radio-browser recorded once from the real API.

mod common;

use std::path::Path;
use std::sync::Arc;

use async_compression::tokio::bufread::ZstdDecoder;
use axum::http::StatusCode;
use common::radio::{Pages, catalog, fake_radio_browser, run_job};
use melodico_core::db::testing::temp_db;
use melodico_core::radio::parse;
use serde_json::Value;
use tokio::io::{AsyncReadExt, BufReader};

const PAGE_0: &str = include_str!("fixtures/radio/stations-0.json");
const PAGE_40: &str = include_str!("fixtures/radio/stations-40.json");

/// The recorded pages, the first with its first station turned into an HLS stream, and the
/// stations melodico should keep from them, sorted.
fn recorded() -> (String, String, Vec<String>) {
    let mut first: Vec<Value> = serde_json::from_str(PAGE_0).unwrap();
    first[0]["hls"] = 1.into();
    let first = serde_json::to_string(&first).unwrap();
    let mut kept: Vec<String> = [first.as_str(), PAGE_40]
        .into_iter()
        .flat_map(|page| parse(page.as_bytes()).unwrap())
        .filter(|s| s.hls == 0 && s.lastcheckok == 1 && !s.url.is_empty())
        .map(|s| s.uuid)
        .collect();
    kept.sort();
    kept.dedup();
    (first, PAGE_40.to_owned(), kept)
}

/// The pages at offsets 0 and 40, then an empty one, as radio-browser ends a list.
fn pages(first: String, second: String) -> Pages {
    Arc::new(move |offset, limit| {
        assert_eq!(limit, 40);
        let body = match offset {
            0 => first.clone(),
            40 => second.clone(),
            _ => "[]".to_owned(),
        };
        (StatusCode::OK, body)
    })
}

/// The stations of a raw catalog file.
async fn raw(path: &Path) -> Vec<Value> {
    let file = tokio::fs::File::open(path).await.unwrap();
    let mut json = String::new();
    ZstdDecoder::new(BufReader::new(file))
        .read_to_string(&mut json)
        .await
        .unwrap();
    serde_json::from_str(&json).unwrap()
}

#[tokio::test]
async fn the_catalog_is_imported_page_by_page() {
    let (dir, db) = temp_db().await;
    let radio = dir.path().join("radio");
    std::fs::create_dir_all(&radio).unwrap();
    std::fs::write(radio.join("catalog-20200101.json.zst"), b"old").unwrap();
    let (first, second, kept) = recorded();
    let hls = parse(first.as_bytes()).unwrap()[0].uuid.clone();
    let server = fake_radio_browser(pages(first, second)).await;

    let (state, error) = run_job(&db, dir.path(), server, 40).await;
    assert_eq!((state.as_str(), error), ("done", None));
    let stations = catalog(&db).await;
    assert!(stations.len() > 60, "{} stations", stations.len());
    assert_eq!(stations, kept);
    assert!(!stations.contains(&hls));

    // Only the new raw file is left, with every station of both pages.
    let files: Vec<_> = std::fs::read_dir(&radio)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let name = files[0].file_name().unwrap().to_str().unwrap();
    assert!(
        name.starts_with("catalog-20") && name.ends_with(".json.zst"),
        "{name}"
    );
    assert_eq!(raw(&files[0]).await.len(), 80);
}

#[tokio::test]
async fn a_failed_update_keeps_the_catalog_as_it_was() {
    let (dir, db) = temp_db().await;
    let (first, second, kept) = recorded();
    let server = fake_radio_browser(pages(first.clone(), second)).await;
    run_job(&db, dir.path(), server, 40).await;

    // The second page fails on the only server.
    let failing: common::radio::Pages = Arc::new(move |offset, _| match offset {
        0 => (StatusCode::OK, first.clone()),
        _ => (StatusCode::BAD_GATEWAY, "down".to_owned()),
    });
    let server = fake_radio_browser(failing).await;
    let (state, error) = run_job(&db, dir.path(), server, 40).await;
    assert_eq!(state, "failed");
    assert!(error.unwrap().contains("no server answered"));
    assert_eq!(catalog(&db).await, kept);
    let files = std::fs::read_dir(dir.path().join("radio")).unwrap().count();
    assert_eq!(files, 1, "the raw file of the first update only");
}

#[tokio::test]
async fn a_failed_swap_keeps_the_catalog_and_its_raw_file() {
    let (dir, db) = temp_db().await;
    let radio = dir.path().join("radio");
    std::fs::create_dir_all(&radio).unwrap();
    let old = radio.join("catalog-20200101.json.zst");
    std::fs::write(&old, b"old").unwrap();
    // An index with the name the swap gives to its own makes the swap fail.
    for statement in [
        "CREATE TABLE other (x)",
        "DROP INDEX radio_stations_place",
        "CREATE INDEX radio_stations_place ON other (x)",
    ] {
        sqlx::query(statement).execute(db.write()).await.unwrap();
    }
    let (first, second, _) = recorded();
    let server = fake_radio_browser(pages(first, second)).await;
    let (state, _) = run_job(&db, dir.path(), server, 40).await;
    assert_eq!(state, "failed");
    assert_eq!(catalog(&db).await, Vec::<String>::new());
    let files: Vec<_> = std::fs::read_dir(&radio)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files, [old]);
    let new: Option<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE name = 'radio_stations_new'")
            .fetch_optional(db.read())
            .await
            .unwrap();
    assert_eq!(new, None);
}

#[tokio::test]
async fn an_empty_or_truncated_answer_keeps_the_catalog_as_it_was() {
    let (dir, db) = temp_db().await;
    let (first, second, kept) = recorded();
    let server = fake_radio_browser(pages(first.clone(), second)).await;
    run_job(&db, dir.path(), server, 40).await;

    let empty: Pages = Arc::new(|_, _| (StatusCode::OK, "[]".to_owned()));
    // The first page only, as if the server held a fraction of the catalog.
    let truncated: Pages = Arc::new(move |offset, _| match offset {
        0 => (StatusCode::OK, first.clone()),
        _ => (StatusCode::OK, "[]".to_owned()),
    });
    for answer in [empty, truncated] {
        let server = fake_radio_browser(answer).await;
        let (state, error) = run_job(&db, dir.path(), server, 40).await;
        assert_eq!(state, "failed");
        assert!(error.unwrap().contains("the catalog stays as it was"));
        assert_eq!(catalog(&db).await, kept);
    }
}

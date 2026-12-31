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
    let exposition = melodico_core::metrics::metrics().render(&db);
    for expected in [
        r#"radio_catalog_pages_total{result="empty"} "#,
        r#"radio_catalog_entries_total{result="unsupported"} "#,
        r#"radio_catalog_entries_total{result="accepted"} "#,
    ] {
        assert!(exposition.contains(expected));
    }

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

#[tokio::test]
async fn duplicate_stations_count_once_and_refusals_do_not_replace_the_catalog() {
    let (dir, db) = temp_db().await;
    let station = serde_json::json!({"stationuuid":"one","name":"One","url":"https://radio.example/","lastcheckok":1});
    let repeated = serde_json::json!([station, station]).to_string();
    let server = fake_radio_browser(Arc::new(move |_, _| (StatusCode::OK, repeated.clone()))).await;
    assert_eq!(run_job(&db, dir.path(), server, 40).await.0, "done");
    assert_eq!(catalog(&db).await, ["one"]);
    let text = melodico_core::metrics::metrics().render(&db);
    assert!(text.contains(r#"radio_catalog_entries_total{result="duplicate"} "#));
    let bad = fake_radio_browser(Arc::new(|_, _| (StatusCode::OK, "invalid".to_owned()))).await;
    assert_eq!(run_job(&db, dir.path(), bad, 40).await.0, "failed");
    assert_eq!(catalog(&db).await, ["one"]);
    let text = melodico_core::metrics::metrics().render(&db);
    assert!(text.contains(r#"radio_catalog_rejections_total{reason="invalid"} "#));
}

#[tokio::test]
async fn cancellation_during_the_final_page_keeps_the_published_table() {
    use axum::{Router, routing::get};
    use melodico_core::{
        events::Events,
        jobs::{Jobs, Trigger},
    };
    use melodico_providers::radio_browser::catalog::job_from;
    use std::time::Duration;
    use tokio::{net::TcpListener, sync::Notify};

    let (dir, db) = temp_db().await;
    let (first, second, kept) = recorded();
    let source = fake_radio_browser(pages(first, second)).await;
    assert_eq!(run_job(&db, dir.path(), source, 40).await.0, "done");
    let unavailable =
        fake_radio_browser(Arc::new(|_, _| (StatusCode::BAD_GATEWAY, "down".into()))).await;
    let ready = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let arrived = ready.clone();
    let resume = release.clone();
    let app = Router::new().route(
        "/json/stations",
        get(move || {
            let arrived = arrived.clone();
            let resume = resume.clone();
            async move {
                arrived.notify_one();
                resume.notified().await;
                PAGE_0
            }
        }),
    );
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fallback = format!("http://{}/", socket.local_addr().unwrap())
        .parse()
        .unwrap();
    tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
    let job = job_from(
        db.clone(),
        dir.path(),
        Some(vec![unavailable, fallback]),
        100,
    );
    let jobs = Jobs::new(db.clone(), Events::default(), [("radio_catalog", job)])
        .await
        .unwrap();
    let id = jobs
        .start("radio_catalog", Trigger::Schedule)
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), ready.notified())
        .await
        .unwrap();
    assert!(jobs.cancel("radio_catalog").await);
    release.notify_one();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let state: String = sqlx::query_scalar("SELECT state FROM jobs WHERE id=?")
                .bind(id)
                .fetch_one(db.read())
                .await
                .unwrap();
            if state != "running" {
                assert_eq!(state, "cancelled");
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(catalog(&db).await, kept);
    let text = melodico_core::metrics::metrics().render(&db);
    assert!(text.contains(r#"radio_catalog_failovers_total{reason="other"} "#));
}

#[tokio::test]
async fn archive_failure_aborts_publication_but_old_file_cleanup_is_best_effort() {
    let (dir, db) = temp_db().await;
    let radio = dir.path().join("radio");
    std::fs::create_dir_all(&radio).unwrap();
    let current = radio.join(format!(
        "catalog-{}.json.zst",
        jiff::Timestamp::now().strftime("%Y%m%d")
    ));
    std::fs::create_dir(&current).unwrap();
    let old = radio.join("catalog-20000101.json.zst");
    std::fs::write(&old, b"old").unwrap();
    let (first, second, kept) = recorded();
    let server = fake_radio_browser(pages(first, second)).await;
    let (state, error) = run_job(&db, dir.path(), server.clone(), 40).await;
    assert_eq!(state, "failed");
    assert_eq!(error.as_deref(), Some("radio catalog archive I/O failed"));
    assert_eq!(catalog(&db).await.len(), 0);
    assert_eq!(std::fs::read(&old).unwrap(), b"old");
    std::fs::remove_dir(current).unwrap();
    std::fs::remove_file(&old).unwrap();
    std::fs::create_dir(old).unwrap();
    assert_eq!(run_job(&db, dir.path(), server, 40).await.0, "done");
    assert_eq!(catalog(&db).await, kept);
}

#[tokio::test]
async fn exact_half_is_allowed_and_a_smaller_fraction_is_rejected() {
    for (count, expected) in [(5, "failed"), (4, "done")] {
        let (dir, db) = temp_db().await;
        let stations = |n: usize| -> Pages {
            let entries: Vec<_> = (0..n)
                .map(|id| {
                    serde_json::json!({
                        "stationuuid": id.to_string(),
                        "name": "Radio",
                        "url": "https://radio.example/",
                        "lastcheckok": 1
                    })
                })
                .collect();
            let body = serde_json::to_string(&entries).unwrap();
            Arc::new(move |_, _| (StatusCode::OK, body.clone()))
        };
        let initial = fake_radio_browser(stations(count)).await;
        assert_eq!(run_job(&db, dir.path(), initial, 40).await.0, "done");
        let candidate = fake_radio_browser(stations(2)).await;
        assert_eq!(run_job(&db, dir.path(), candidate, 40).await.0, expected);
        assert_eq!(
            catalog(&db).await.len(),
            if expected == "done" { 2 } else { count }
        );
    }
}

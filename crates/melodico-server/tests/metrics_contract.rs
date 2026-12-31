//! Check the full exposition against the published finite label domains.
//! Exercise every live family so a new label cannot hide in an unused family.
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use melodico_core::db::Db;
use melodico_core::metrics::metrics;
use serde::Deserialize;

#[derive(Deserialize)]
struct Contract {
    rest_paths: usize,
    extra: Vec<String>,
    families: BTreeMap<String, Family>,
}

#[derive(Deserialize)]
struct Family {
    kind: String,
    unit: Option<String>,
    labels: BTreeMap<String, Vec<String>>,
    bounds: Vec<f64>,
}

type Labels<'a> = BTreeMap<&'a str, &'a str>;

fn parse(series: &str) -> (&str, Labels<'_>) {
    let Some((name, body)) = series.split_once('{') else {
        return (series, Labels::new());
    };
    if body == "}" {
        return (name, Labels::new());
    }
    let mut labels = Labels::new();
    for pair in body.strip_suffix('}').unwrap().split(',') {
        let (key, quoted) = pair.split_once('=').unwrap();
        let value = quoted.strip_prefix('"').unwrap().strip_suffix('"').unwrap();
        assert!(labels.insert(key, value).is_none(), "{series}");
    }
    (name, labels)
}

impl Family {
    fn check(&self, mut labels: Labels<'_>, routes: &BTreeSet<String>) {
        for (keys, choices) in &self.labels {
            let value = keys
                .split(',')
                .map(|key| {
                    labels
                        .remove(key)
                        .unwrap_or_else(|| panic!("missing {key}"))
                })
                .collect::<Vec<_>>()
                .join(",");
            let allowed = match choices[0].as_str() {
                "@route" => routes.contains(&value),
                "@status" => {
                    value.len() == 3 && value.parse::<u16>().is_ok_and(|s| (100..=999).contains(&s))
                }
                "@version" => value == env!("CARGO_PKG_VERSION"),
                _ => choices.contains(&value),
            };
            assert!(allowed, "outside domain {keys}={value}");
        }
        assert!(labels.is_empty(), "unexpected dimensions {labels:?}");
    }

    fn columns(&self) -> BTreeSet<String> {
        match self.kind.as_str() {
            "counter" => BTreeSet::from(["_total".into()]),
            "gauge" => BTreeSet::from([String::new()]),
            "histogram" => self
                .bounds
                .iter()
                .map(|limit| format!("{limit:?}"))
                .chain(["+Inf".into(), "_count".into(), "_sum".into()])
                .collect(),
            _ => panic!("unexpected type"),
        }
    }
}

fn check_exposition(text: &str) {
    let contract: Contract = serde_json::from_str(include_str!("fixtures/metrics.json")).unwrap();
    let mut routes: BTreeSet<_> = melodico_server::routes::table()
        .into_iter()
        .map(|r| format!("/api{}", r.path))
        .collect();
    assert_eq!(routes.len(), contract.rest_paths);
    assert_eq!(contract.extra[0], "unmatched");
    assert_eq!(&contract.extra[1..], melodico_server::metrics::EXTRA_ROUTES);
    routes.extend(contract.extra);

    let mut types = BTreeSet::new();
    let mut units = BTreeSet::new();
    let mut samples = BTreeMap::new();
    for line in text.lines() {
        if let Some(descriptor) = line.strip_prefix("# TYPE ") {
            let (name, kind) = descriptor.split_once(' ').unwrap();
            assert_eq!(contract.families[name].kind, kind);
            assert!(types.insert(name));
        } else if let Some(descriptor) = line.strip_prefix("# UNIT ") {
            let (name, unit) = descriptor.split_once(' ').unwrap();
            assert_eq!(contract.families[name].unit.as_deref(), Some(unit));
            assert!(units.insert(name));
        } else if !line.starts_with('#') {
            let (series, value) = line.rsplit_once(' ').unwrap();
            assert!(value.parse::<f64>().unwrap().is_finite());
            let (name, mut labels) = parse(series);
            let (base, suffix) = ["_total", "_bucket", "_count", "_sum", ""]
                .into_iter()
                .find_map(|s| name.strip_suffix(s).map(|base| (base, s)))
                .unwrap();
            let family = &contract.families[base];
            let column = if suffix == "_bucket" {
                assert_eq!(family.kind, "histogram");
                labels.remove("le").unwrap()
            } else {
                suffix
            };
            family.check(labels.clone(), &routes);
            let columns = samples.entry((base, labels)).or_insert_with(BTreeSet::new);
            assert!(columns.insert(column.to_owned()), "duplicate {line}");
        }
    }
    for (name, family) in &contract.families {
        assert!(types.contains(name.as_str()), "missing {name}");
        assert_eq!(
            units.contains(name.as_str()),
            family.unit.is_some(),
            "{name}"
        );
        assert!(
            samples.keys().any(|(base, _)| *base == name),
            "no samples for {name}"
        );
    }
    for ((name, _), columns) in samples {
        assert_eq!(columns, contract.families[name].columns(), "{name}");
    }
}

#[path = "metrics_contract/observations.rs"]
mod observations;
use observations::{
    access_samples, exercise_caches, exercise_providers, exercise_radio, http_samples,
    record_archives, record_collection, record_jobs, record_playback,
};

#[tokio::test]
async fn every_sample_has_the_expected_type_unit_dimensions_and_buckets() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    let registry = metrics();
    registry.runtime_wakeup(Duration::from_secs(2), 2);
    access_samples();
    http_samples();
    registry.http_routes(std::iter::once("/healthz".to_owned()));
    registry.http_request("GET", "/healthz", 200, Duration::ZERO);
    record_jobs(&db).await;
    record_collection(&db).await;
    registry.observe_libraries(&db).await;
    let library = melodico_core::metrics::LibraryKind::Music;
    drop(library.phase("walk"));
    library.files("read", 1);
    library.scan(true).finish("ok");
    library.stopped("empty");
    registry.watcher_batch("scheduled");
    registry.catalog_page("ok");
    registry.catalog_rejected("empty");
    registry.catalog_failover("timeout");
    let mut import = melodico_core::radio::Import::begin(&db).await.unwrap();
    import
        .add(&[melodico_core::radio::Station::default()])
        .await
        .unwrap();
    import.abort().await;
    record_archives(&db, dir.path()).await;
    registry.scan("partial", Duration::from_secs(2), &[("added", 3)]);
    registry.cache_bytes("images", 512);
    record_playback();
    registry.sample_database_files(dir.path()).await;
    registry
        .sample_database_files(&dir.path().join("gone"))
        .await;
    melodico_core::radio::browse::overview(&db).await.unwrap();
    let competing = Db::open(dir.path()).await.unwrap();
    sqlx::query("PRAGMA busy_timeout = 1")
        .execute(competing.write())
        .await
        .unwrap();
    let held = db.begin_write().await.unwrap();
    assert!(competing.begin_write().await.is_err());
    held.rollback().await.unwrap();
    exercise_providers();
    exercise_caches().await;
    exercise_radio();
    check_exposition(&registry.render(&db));
}

#[test]
#[should_panic(expected = "unexpected dimensions")]
fn rejects_an_extra_label() {
    check_exposition(r#"melodico_streams_active{who="example"} 0"#);
}

#[test]
#[should_panic(expected = "outside domain")]
fn rejects_an_unbounded_route() {
    check_exposition(
        r#"melodico_http_requests_total{method="GET",route="/api/tracks/1",status="200"} 1"#,
    );
}

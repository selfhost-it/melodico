use std::time::Duration;

use super::Metrics;
use crate::db::testing::temp_db;

#[tokio::test]
async fn the_metrics_hold_what_was_recorded() {
    let (_dir, db) = temp_db().await;
    let metrics = Metrics::new();
    metrics.http_routes(std::iter::once("/api/items/{id}".to_owned()));
    metrics.http_request("GET", "/api/items/{id}", 200, Duration::from_millis(3));
    metrics.http_request("GET", "/api/items/{id}", 200, Duration::from_secs(20));
    metrics.job_failed("backup");
    metrics.scan(
        "full",
        Duration::from_secs(3),
        &[("added", 12), ("missing", 0)],
    );
    metrics.scan("full", Duration::from_secs(1), &[("added", 2)]);
    metrics.cache_bytes("images", 2048);
    metrics.http_request("RND1", "unmatched", 405, Duration::from_millis(1));
    metrics.http_request("RND2", "unmatched", 405, Duration::from_millis(1));
    let (_playing, ended) = (metrics.stream(), metrics.stream());
    drop(ended);
    let text = metrics.render(&db);
    for line in [
        r#"melodico_http_requests_total{method="GET",route="/api/items/{id}",status="200"} 2"#,
        r#"melodico_http_request_duration_seconds_count{method="GET",route="/api/items/{id}"} 2"#,
        r#"melodico_http_request_duration_seconds_bucket{le="0.004",method="GET",route="/api/items/{id}"} 1"#,
        r#"melodico_http_request_duration_seconds_bucket{le="+Inf",method="GET",route="/api/items/{id}"} 2"#,
        r#"melodico_jobs_failed_total{kind="backup"} 1"#,
        r#"melodico_scan_duration_seconds_count{scope="full"} 2"#,
        r#"melodico_scan_tracks_total{change="added"} 14"#,
        r#"melodico_scan_tracks_total{change="missing"} 0"#,
        r#"melodico_http_requests_total{method="other",route="unmatched",status="405"} 2"#,
        r#"melodico_db_connections_max{pool="write"} 1"#,
        "melodico_streams_active 1",
        r#"melodico_cache_bytes{cache="images"} 2048"#,
    ] {
        assert!(text.lines().any(|l| l == line), "no {line} in\n{text}");
    }
    // sqlx hands the write connection back to the pool asynchronously, so it may still be busy here.
    let connections = |state: &str| -> u32 {
        let prefix = format!(r#"melodico_db_connections{{pool="write",state="{state}"}} "#);
        let line = text.lines().find_map(|l| l.strip_prefix(&prefix));
        line.and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("no {prefix} in\n{text}"))
    };
    assert_eq!(connections("idle") + connections("busy"), 1, "{text}");
    assert!(text.ends_with("# EOF\n"), "{text}");
}

#[tokio::test]
async fn only_the_first_route_table_and_fixed_label_values_can_create_series() {
    let (_dir, db) = temp_db().await;
    let registry = Metrics::new();
    registry.http_routes(std::iter::once("/healthz".to_owned()));
    registry.http_routes(std::iter::once("/private".to_owned()));
    registry.http_request("GET", "/private", 500, Duration::ZERO);
    registry.http_request("GET", "/healthz", 9999, Duration::ZERO);
    registry.scan("private", Duration::ZERO, &[]);
    registry.cache_bytes("private", 50);
    for _ in 0..1000 {
        let n = getrandom::u64().unwrap();
        let name = format!("private-{n}");
        registry.job_failed(&name);
        registry.http_request(&name, &format!("/{name}"), 405, Duration::ZERO);
    }
    let text = registry.render(&db);
    assert!(!text.contains("private"));
    assert!(!text.contains(r#"status="9999""#));
    assert!(text.contains(
        r#"melodico_http_requests_total{method="other",route="unmatched",status="405"} 1000"#
    ));
    assert!(text.contains(
        r#"melodico_http_requests_total{method="GET",route="unmatched",status="500"} 1"#
    ));
}

fn check_registrations(registry: &super::Domains) {
    let contract: serde_json::Value = serde_json::from_str(include_str!(
        "../../../melodico-server/tests/fixtures/metrics.json"
    ))
    .unwrap();
    let mut expected = contract["families"].as_object().unwrap().clone();
    for name in &registry.names {
        assert!(
            expected.remove(name).is_some(),
            "unlisted or duplicate registration {name}"
        );
    }
    assert!(expected.is_empty(), "unregistered families {expected:?}");
}

#[test]
fn the_catalog_covers_even_dormant_families() {
    check_registrations(&Metrics::new().registry);
}

#[test]
#[should_panic(expected = "unlisted or duplicate registration melodico_rare_failure")]
fn a_never_observed_family_must_be_declared() {
    use prometheus_client::metrics::{counter::Counter, family::Family};

    let mut registry = Metrics::new().registry;
    let dormant = Family::<Vec<(String, String)>, Counter>::default();
    registry
        .domain()
        .register("rare_failure", "A test counter", dormant);
    assert!(!registry.render().contains("rare_failure"));
    check_registrations(&registry);
}

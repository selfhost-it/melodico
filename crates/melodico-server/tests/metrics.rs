//! The metrics: on an address of their own, only with `metrics.enabled`, in a format Prometheus
//! reads.

mod serve;

use serve::{Server, free_port, get};

/// Checks `text` against the `OpenMetrics` text format: metadata, samples, `# EOF` at the end.
fn assert_openmetrics(text: &str) {
    let valid_name = |name: &str| {
        !name.is_empty()
            && name.char_indices().all(|(i, c)| {
                c.is_ascii_alphabetic() || c == '_' || c == ':' || (i > 0 && c.is_ascii_digit())
            })
    };
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.last(), Some(&"# EOF"), "{text}");
    for line in &lines[..lines.len() - 1] {
        if let Some(metadata) = line.strip_prefix("# ") {
            let mut parts = metadata.splitn(3, ' ');
            let kind = parts.next().unwrap_or_default();
            assert!(["HELP", "TYPE", "UNIT"].contains(&kind), "{line}");
            assert!(parts.next().is_some_and(valid_name), "{line}");
            continue;
        }
        let (series, value) = line.rsplit_once(' ').unwrap_or_else(|| panic!("{line}"));
        assert!(value.parse::<f64>().is_ok(), "{line}");
        let (name, labels) = series.split_at(series.find('{').unwrap_or(series.len()));
        assert!(valid_name(name), "{line}");
        assert!(
            labels.is_empty() || (labels.starts_with('{') && labels.ends_with('}')),
            "{line}"
        );
    }
}

#[test]
fn without_metrics_enabled_nothing_serves_them() {
    let metrics = format!("127.0.0.1:{}", free_port());
    let mut server = Server::start(&[("MELODICO_METRICS__LISTEN", &metrics)]);
    assert!(get(&metrics, "/metrics").is_err(), "{metrics} answers");
    let (status, _, _) = get(&server.listen, "/metrics").unwrap();
    assert_eq!(status, 404, "the main port serves no metrics");
    assert!(server.stop().success());
}

#[test]
fn enabled_metrics_are_valid_openmetrics() {
    let metrics = format!("127.0.0.1:{}", free_port());
    let mut server = Server::start(&[
        ("MELODICO_METRICS__ENABLED", "true"),
        ("MELODICO_METRICS__LISTEN", &metrics),
    ]);
    let (status, _, _) = get(&server.listen, "/api/server/info").unwrap();
    assert_eq!(status, 200);
    let (status, head, body) = get(&metrics, "/metrics").unwrap();
    assert_eq!(status, 200, "{head}");
    assert!(
        head.to_ascii_lowercase()
            .contains("content-type: application/openmetrics-text; version=1.0.0"),
        "{head}"
    );
    assert_openmetrics(&body);
    for series in [
        r#"melodico_http_requests_total{method="GET",route="/healthz",status="200"} "#,
        r#"melodico_http_requests_total{method="GET",route="/api/server/info",status="200"} "#,
        r#"melodico_db_connections{pool="read",state="idle"} "#,
    ] {
        assert!(
            body.lines().any(|line| line.starts_with(series)),
            "no {series}in\n{body}"
        );
    }
    let (status, _, _) = get(&metrics, "/healthz").unwrap();
    assert_eq!(status, 404, "the metrics address serves /metrics only");
    assert!(server.stop().success());
}

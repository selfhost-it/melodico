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

/// The original families in the 0.1.0-rc.20 reference. Metadata names do not
/// include the counter suffix. Empty families have no metadata either.
const REFERENCE: [&str; 10] = [
    "http_requests counter",
    "http_request_duration_seconds histogram",
    "jobs_failed counter",
    "db_connections gauge",
    "db_connections_max gauge",
    "scan_duration_seconds histogram",
    "scan_tracks counter",
    "streams_active gauge",
    "transcodes_active gauge",
    "cache_bytes gauge",
];

// A missing music folder fails the startup scan even with timed jobs off.
// Wait for catch-up to finish before comparing snapshots.
fn after_startup_scan(endpoint: &str) -> String {
    let start = std::time::Instant::now();
    loop {
        let (_, _, body) = get(endpoint, "/metrics").unwrap();
        if body
            .lines()
            .any(|l| l == r#"melodico_jobs_failed_total{kind="scan"} 1"#)
            && body.lines().any(|line| {
                line.strip_prefix(r#"melodico_job_last_success_timestamp_seconds{kind="backup"} "#)
                    .is_some_and(|t| t != "0")
            })
            && body.contains(r#"melodico_database_file_bytes{file="shm"} "#)
        {
            return body;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "{body}"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn the_reference_survives_restart_but_request_series_do_not() {
    let endpoint = format!("127.0.0.1:{}", free_port());
    let data = tempfile::tempdir().unwrap();
    let env = [
        ("MELODICO_DATA_DIR", data.path().to_str().unwrap()),
        ("MELODICO_JOBS__SCHEDULED", "false"),
        ("MELODICO_METRICS__ENABLED", "true"),
        ("MELODICO_METRICS__LISTEN", &endpoint),
    ];
    let route = "/api/server/info";
    for count in [2, 1] {
        let mut server = Server::start(&env);
        let fresh = after_startup_scan(&endpoint);
        assert_openmetrics(&fresh);
        for family in REFERENCE {
            let expected = format!("# TYPE melodico_{family}");
            let empty = matches!(
                family,
                "scan_duration_seconds histogram" | "scan_tracks counter"
            );
            assert_eq!(fresh.lines().any(|l| l == expected), !empty, "{expected}");
        }
        for unit in ["http_request_duration_seconds seconds", "cache_bytes bytes"] {
            let expected = format!("# UNIT melodico_{unit}");
            assert!(fresh.lines().any(|l| l == expected), "{expected}");
        }
        assert!(!fresh.contains(route));
        assert!(!fresh.contains("melodico_scan_tracks_total{"));
        assert!(fresh.lines().any(|l| l == "melodico_streams_active 0"));
        assert!(fresh.lines().any(|l| l == "melodico_transcodes_active 0"));

        for _ in 0..count {
            assert_eq!(get(&server.listen, route).unwrap().0, 200);
        }
        let (_, _, active) = get(&endpoint, "/metrics").unwrap();
        // Reference, identity and cumulative allowances for the active domains.
        let samples = active.lines().filter(|l| !l.starts_with('#')).count();
        assert!(samples <= 302, "{samples} samples");
        assert!(active.len() <= 28_473, "{} bytes", active.len());
        for expected in [
            r#"melodico_library_scan_seconds_count{library="music",scope="full"} 1"#,
            r#"melodico_scan_phase_seconds_count{library="music",phase="walk"} 1"#,
            r#"melodico_library_scan_runs_total{library="music",result="guard"} 1"#,
            r#"melodico_library_guard_stops_total{library="music",reason="unavailable"} 1"#,
        ] {
            assert!(active.lines().any(|line| line == expected), "{expected}");
        }
        let labels = format!(r#"method="GET",route="{route}""#);
        for sample in [
            format!(r#"melodico_http_requests_total{{{labels},status="200"}} {count}"#),
            format!("melodico_http_request_duration_seconds_count{{{labels}}} {count}"),
            format!(
                r#"melodico_http_request_duration_seconds_bucket{{le="+Inf",{labels}}} {count}"#
            ),
        ] {
            assert!(active.lines().any(|l| l == sample), "{sample}");
        }
        assert!(server.stop().success());
    }
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn random_requests(address: &str) {
    let n = getrandom::u64().unwrap() >> 1;
    get(address, &format!("/api/tracks/{n}/stream?name=private-{n}")).unwrap();
    get(address, &format!("/api/private-{n}/not-found")).unwrap();
}

fn inventory(endpoint: &str, before: u64, ready: u64) -> (u64, std::collections::BTreeSet<String>) {
    let (status, _, body) = get(endpoint, "/metrics").unwrap();
    assert_eq!(status, 200);
    assert_openmetrics(&body);
    assert!(!body.contains("private-"));
    let build = format!(
        r#"melodico_build_info{{version="{}"}} 1"#,
        env!("CARGO_PKG_VERSION")
    );
    let identities: Vec<_> = body
        .lines()
        .filter(|l| l.starts_with("melodico_build_info"))
        .collect();
    assert_eq!(identities, [build.as_str()]);
    let starts: Vec<_> = body
        .lines()
        .filter_map(|line| line.strip_prefix("melodico_process_start_time_seconds "))
        .collect();
    assert_eq!(starts.len(), 1);
    let started = starts[0].parse::<u64>().unwrap();
    assert!((before..=ready).contains(&started));
    let mut keys = std::collections::BTreeSet::new();
    for line in body.lines().filter(|line| !line.starts_with('#')) {
        let (key, _) = line.rsplit_once(' ').unwrap();
        assert!(keys.insert(key.to_owned()));
    }
    (started, keys)
}

#[test]
fn concurrent_scrapes_keep_one_identity_and_a_fixed_inventory_across_random_paths() {
    let endpoint = format!("127.0.0.1:{}", free_port());
    let before = unix_seconds();
    let mut server = Server::start(&[
        ("MELODICO_LOG", "error"),
        ("MELODICO_JOBS__SCHEDULED", "false"),
        ("MELODICO_METRICS__ENABLED", "true"),
        ("MELODICO_METRICS__LISTEN", &endpoint),
    ]);
    let ready = unix_seconds();
    after_startup_scan(&endpoint);
    random_requests(&server.listen);
    let initial = inventory(&endpoint, before, ready);
    assert!(
        initial
            .1
            .iter()
            .any(|k| k.contains(r#"route="/api/tracks/{id}/stream""#))
    );
    assert!(initial.1.iter().any(|k| k.contains(r#"route="unmatched""#)));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..20 {
                    random_requests(&server.listen);
                    assert_eq!(inventory(&endpoint, before, ready), initial);
                }
            });
        }
    });
    assert!(server.stop().success());
}

//! Exercise startup-only configuration against real listeners.
mod serve;

use std::time::{Duration, Instant};

use serve::{Server, free_port, get};

#[test]
fn an_explicit_file_survives_environment_overrides_and_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("melodico.toml");
    let endpoint = format!("127.0.0.1:{}", free_port());
    let file = format!("[metrics]\nenabled = true\nlisten = \"{endpoint}\"\n");
    std::fs::write(&path, &file).unwrap();
    for (enabled, serves) in [("", true), ("false", false), ("true", true)] {
        let mut server = Server::start(&[
            ("MELODICO_DATA_DIR", dir.path().to_str().unwrap()),
            ("MELODICO_CONFIG", path.to_str().unwrap()),
            ("MELODICO_METRICS__ENABLED", enabled),
            ("MELODICO_METRICS__LISTEN", ""),
        ]);
        assert_eq!(get(&server.listen, "/metrics").unwrap().0, 404);
        let response = get(&endpoint, "/metrics");
        if serves {
            let (status, _, body) = response.unwrap();
            assert_eq!(status, 200);
            assert!(body.ends_with("# EOF\n"));
        } else {
            assert!(response.is_err());
        }
        assert!(server.stop().success());
        assert!(get(&endpoint, "/metrics").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), file);
    }
    assert!(
        melodico_server::routes::table()
            .iter()
            .all(|route| !route.path.contains("metrics"))
    );
}

#[test]
fn a_second_instance_cannot_take_over_an_active_metrics_listener() {
    let endpoint = format!("127.0.0.1:{}", free_port());
    let env = [
        ("MELODICO_METRICS__ENABLED", "true"),
        ("MELODICO_METRICS__LISTEN", &endpoint),
    ];
    let mut first = Server::start(&env);
    let mut second = Server::spawn(&env);
    let start = Instant::now();
    loop {
        if let Some(status) = second.child.try_wait().unwrap() {
            assert!(!status.success());
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(second.logs().contains("cannot listen for metrics"));
    assert!(get(&second.listen, "/healthz").is_err());
    assert!(first.healthy());
    assert_eq!(get(&endpoint, "/metrics").unwrap().0, 200);
    assert!(first.stop().success());
}

use crate::metrics::Metrics;

#[test]
fn each_attempt_finishes_once_in_the_last_scope() {
    let registry = Metrics::new();
    registry.playback_capacity(1);
    registry.transcode_unavailable();
    let mut attempt = registry.admission();
    attempt.global();
    let permit = attempt.admitted();
    let waiting = registry.admission();
    let text = registry.registry.render();
    for gauge in ["slots_in_use", "slots_max", "waiting"] {
        assert!(text.contains(&format!("melodico_transcode_{gauge} 1")));
    }
    drop(waiting);
    registry.admission().busy();
    let mut full = registry.admission();
    full.global();
    full.busy();
    drop(permit);
    let text = registry.registry.render();
    for result in [
        "admitted",
        "unavailable",
        "global_busy",
        "user_busy",
        "cancelled",
    ] {
        assert!(text.contains(&format!(
            r#"melodico_transcode_admissions_total{{result="{result}"}} 1"#
        )));
    }
    for line in [
        "melodico_transcode_waiting 0",
        "melodico_transcode_slots_in_use 0",
        r#"melodico_transcode_wait_seconds_count{scope="user"} 4"#,
        r#"melodico_transcode_wait_seconds_count{scope="global"} 2"#,
    ] {
        assert!(text.lines().any(|s| s == line), "{line}");
    }
}

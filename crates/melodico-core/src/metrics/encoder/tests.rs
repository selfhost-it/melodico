use super::{Encoding, Metrics, Outcome};
use tokio_util::sync::CancellationToken;

#[test]
fn failed_launch_has_no_lifetime_and_shutdown_is_distinct_from_cancellation() {
    let registry = Metrics::new();
    let stop = CancellationToken::new();
    let start = || registry.encoder(Encoding::Mp3_128, stop.clone());
    drop(start());
    for outcome in [
        Outcome::Success,
        Outcome::ExitError,
        Outcome::ReadError,
        Outcome::SlowConsumer,
        Outcome::NoOutput,
        Outcome::Cancelled,
    ] {
        let mut child = start();
        child.spawned();
        if matches!(outcome, Outcome::Success) {
            child.output();
            child.output();
        }
        child.reaped();
        child.outcome(outcome);
    }
    let mut child = start();
    child.spawned();
    stop.cancel();
    drop(child);
    let text = registry.registry.render();
    for result in [
        "success",
        "exit_error",
        "read_error",
        "slow_consumer",
        "no_output",
        "cancelled",
        "shutdown",
        "spawn_error",
    ] {
        assert!(text.contains(&format!(
            r#"melodico_transcode_processes_total{{profile="mp3_128",result="{result}"}} 1"#
        )));
    }
    for (name, count) in [
        ("processes_active", 0),
        ("first_output_seconds_count", 1),
        ("process_seconds_count", 7),
    ] {
        assert!(text.contains(&format!(
            r#"melodico_transcode_{name}{{profile="mp3_128"}} {count}"#
        )));
    }
}

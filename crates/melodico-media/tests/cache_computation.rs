//! An isolated registry lets these assertions compare exact counts.
use melodico_core::{
    db::Db,
    metrics::{
        caches::{Cache, Completion},
        metrics,
    },
};
use std::time::Duration;

#[tokio::test]
async fn immediate_permits_and_cancelled_waiters_leave_no_running_builds() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    let cache = Cache::Waveform;
    cache.wait_for(std::future::ready(())).await;
    assert!(!metrics().render(&db).contains("cache_waiting"));
    let build = cache.build();
    {
        let waiting = cache.wait_for(std::future::pending::<()>());
        tokio::pin!(waiting);
        assert!(
            tokio::time::timeout(Duration::from_millis(5), &mut waiting)
                .await
                .is_err()
        );
        let text = metrics().render(&db);
        assert!(text.contains(r#"cache_waiting{cache="waveform"} 1"#));
        assert!(text.contains(r#"cache_builds_active{cache="waveform"} 1"#));
    }
    build.finish(Completion::Timeout);
    drop(cache.build());
    let text = metrics().render(&db);
    for line in [
        r#"cache_waiting{cache="waveform"} 0"#,
        r#"cache_builds_active{cache="waveform"} 0"#,
        r#"cache_wait_seconds_count{cache="waveform"} 1"#,
        r#"cache_build_seconds_count{cache="waveform"} 2"#,
        r#"cache_builds_total{cache="waveform",result="timeout"} 1"#,
        r#"cache_builds_total{cache="waveform",result="cancelled"} 1"#,
    ] {
        assert!(
            text.lines().any(|l| l == format!("melodico_{line}")),
            "missing {line} in {text}"
        );
    }
}

use super::{Api, File, Metrics, Playback};
use crate::db::testing::temp_db;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn each_body_has_one_outcome_even_without_a_final_poll() {
    let (_dir, db) = temp_db().await;
    let registry = Metrics::new();
    let stop = CancellationToken::new();
    let start = || {
        registry.playback(
            Playback::Original(File::Music),
            Api::Rest,
            Some(12),
            stop.clone(),
        )
    };
    let mut full = start();
    full.chunk(0);
    let initial = registry.render(&db);
    assert!(
        initial.contains(
            r#"melodico_audio_first_chunk_seconds_count{medium="music",mode="original"} 0"#
        )
    );
    full.chunk(5);
    full.chunk(7);
    drop(full);
    let mut short = start();
    short.chunk(2);
    short.end(false);
    short.end(true);
    let mut broken = start();
    broken.end(true);
    drop(start());
    let interrupted = start();
    stop.cancel();
    drop(interrupted);
    let text = registry.render(&db);
    let labels = r#"medium="music",api="rest",mode="original""#;
    for result in [
        "complete",
        "early_close",
        "shutdown",
        "io_error",
        "short_read",
    ] {
        let sample =
            format!(r#"melodico_audio_streams_ended_total{{{labels},result="{result}"}} 1"#);
        assert!(text.contains(&sample), "{sample}");
    }
    for (name, value) in [
        ("audio_streams_started_total", 5),
        ("audio_streams_active", 0),
        ("audio_bytes_total", 14),
    ] {
        assert!(text.contains(&format!("melodico_{name}{{{labels}}} {value}")));
    }
    assert!(
        text.contains(
            r#"melodico_audio_first_chunk_seconds_count{medium="music",mode="original"} 2"#
        )
    );
    assert!(text.contains(
        r#"melodico_audio_stream_duration_seconds_count{medium="music",mode="original"} 5"#
    ));
}

#[tokio::test]
async fn a_live_stream_flushes_during_playback_and_tracks_upstream_eof() {
    let (_dir, db) = temp_db().await;
    let registry = Metrics::new();
    let mut live = registry.playback(
        Playback::Radio,
        Api::Subsonic,
        None,
        CancellationToken::new(),
    );
    for _ in 0..16 {
        live.chunk(65536);
    }
    let text = registry.render(&db);
    assert!(text.contains(
        r#"melodico_audio_bytes_total{medium="radio",api="subsonic",mode="live"} 1048576"#
    ));
    live.chunk(7);
    live.end(false);
    let text = registry.render(&db);
    assert!(text.contains(
        r#"melodico_audio_bytes_total{medium="radio",api="subsonic",mode="live"} 1048583"#
    ));
    assert!(text.contains(r#"melodico_audio_streams_ended_total{medium="radio",api="subsonic",mode="live",result="upstream_end"} 1"#));
}

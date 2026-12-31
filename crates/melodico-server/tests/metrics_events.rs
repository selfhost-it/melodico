//! Read SSE bodies in memory to control when a receiver falls behind or leaves.
mod common;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use common::TestApp;
use melodico_core::events::{Audience, CAPACITY};
use melodico_core::metrics::metrics;
use tower::ServiceExt;

#[tokio::test]
async fn lag_drop_reconnect_and_shutdown_each_close_one_subscription() {
    let app = TestApp::start().await;
    let (id, _) = app.user("listener", "user").await;
    let cookie = app.cookie(id, None, None).await;
    let router = melodico_server::app(app.state.clone());
    let probe = Request::head("/api/events")
        .header("cookie", &cookie)
        .body(Body::empty())
        .unwrap();
    let response = router.clone().oneshot(probe).await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    drop(response);
    assert!(
        metrics()
            .render(&app.db)
            .contains("melodico_sse_connection_seconds_count 0")
    );
    let open = || async {
        let request = Request::get("/api/events")
            .header("cookie", &cookie)
            .body(Body::empty())
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), 200);
        response.into_body()
    };
    let lagged = open().await;
    assert!(metrics().render(&app.db).contains("melodico_sse_active 1"));
    for _ in 0..CAPACITY + 3 {
        app.events
            .publish("private-event", Audience::All, &"private-body");
    }
    to_bytes(lagged, 1024).await.unwrap();
    drop(open().await);
    let last = open().await;
    app.state.stopping.cancel();
    to_bytes(last, 1024).await.unwrap();
    let text = metrics().render(&app.db);
    assert!(!text.contains("private-"));
    for expected in [
        "melodico_sse_active 0",
        "melodico_sse_connection_seconds_count 3",
        "melodico_sse_skipped_events_total 3",
        r#"melodico_sse_ends_total{reason="lagged"} 1"#,
        r#"melodico_sse_ends_total{reason="client_left"} 1"#,
        r#"melodico_sse_ends_total{reason="shutdown"} 1"#,
    ] {
        assert!(
            text.lines().any(|line| line == expected),
            "missing {expected} in {text}"
        );
    }
}

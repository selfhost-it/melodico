//! Exercise the real middleware with a response whose body stays pending.
use std::future::{Future, pending};
use std::sync::Arc;
use std::task::{Context, Waker};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{Request, StatusCode};
use axum::routing::get;
use melodico_core::db::Db;
use melodico_core::metrics::metrics;
use tower::ServiceExt;

#[tokio::test]
async fn each_handler_ends_once_before_body_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    let api = Router::new()
        .route("/panic", get(|| async { panic!("boom") }))
        .route(
            "/failed",
            get(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
        )
        .route("/pending", get(pending::<()>))
        .route(
            "/track/{id}",
            get(|| async {
                Body::from_stream(futures_util::stream::pending::<Result<Bytes, std::io::Error>>())
            }),
        );
    let app = melodico_server::router(
        api,
        Router::new(),
        Router::new(),
        Router::new().route(
            "/rest/slow-form",
            get(|| async { StatusCode::REQUEST_TIMEOUT }),
        ),
        Arc::default(),
    );
    let send = |path: &str| {
        app.clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
    };
    tokio::time::pause();

    let mut abandoned = Box::pin(send("/api/pending"));
    assert!(
        abandoned
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    assert!(
        metrics()
            .render(&db)
            .contains(r#"melodico_http_handlers_active{api="rest"} 1"#)
    );
    drop(abandoned);
    assert_eq!(
        send("/api/pending").await.unwrap().status(),
        StatusCode::GATEWAY_TIMEOUT
    );
    for path in [
        "/api/panic",
        "/api/failed",
        "/rest/private",
        "/rest/slow-form",
        "/_app/private",
        "/private",
    ] {
        send(path).await.unwrap();
    }
    let stream = send("/api/track/private?token=private").await.unwrap();
    assert_eq!(stream.status(), StatusCode::OK);
    let text = metrics().render(&db);
    assert!(!text.contains("private"));
    for api in ["rest", "subsonic", "assets", "other"] {
        assert!(text.contains(&format!(
            r#"melodico_http_handlers_active{{api="{api}"}} 0"#
        )));
    }
    for (api, result, count) in [
        ("rest", "cancelled", 1),
        ("rest", "timeout", 1),
        ("rest", "panic", 1),
        ("rest", "response", 2),
        ("subsonic", "response", 1),
        ("subsonic", "timeout", 1),
        ("assets", "response", 1),
        ("other", "response", 1),
    ] {
        let line =
            format!(r#"melodico_http_handler_ends_total{{api="{api}",result="{result}"}} {count}"#);
        assert!(text.lines().any(|l| l == line), "missing {line} in {text}");
    }
    drop(stream);
}

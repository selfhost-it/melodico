//! Router and middleware: JSON errors, panics, body limit, timeout, compression, request id.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::header::{ACCEPT_ENCODING, ALLOW, CONTENT_ENCODING, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::Value;
use tower::ServiceExt;

fn app() -> Router {
    let api = Router::new()
        .route("/panic", get(|| async { panic!("boom") }))
        .route(
            "/fail",
            get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "db at /var/lib/melodico") }),
        )
        .route(
            "/echo",
            post(|body: Bytes| async move { body.len().to_string() }),
        )
        .route("/json", post(|_: axum::Json<Value>| async { "ok" }))
        .route(
            "/slow",
            get(|| async { tokio::time::sleep(Duration::from_secs(60)).await }),
        )
        .route("/list", get(|| async { axum::Json(vec!["track"; 100]) }))
        .route(
            "/audio",
            get(|| async { ([(CONTENT_TYPE, "audio/mpeg")], vec![0_u8; 4096]) }),
        )
        .route(
            "/cover",
            get(|| async { ([(CONTENT_TYPE, "image/jpeg")], vec![0_u8; 4096]) }),
        );
    let uploads = Router::new().route(
        "/upload",
        post(|body: Bytes| async move { body.len().to_string() }),
    );
    melodico_server::router(api, Router::new(), uploads, Router::new(), Arc::default())
}

async fn send(request: Request<Body>) -> Response {
    app().oneshot(request).await.unwrap()
}

fn get_request(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

/// The status and `error.code` of a JSON error response.
async fn error(response: Response) -> (StatusCode, String) {
    let status = response.status();
    let kind = response.headers()[CONTENT_TYPE]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(kind.starts_with("application/json"), "{kind}");
    let body = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert!(json["error"]["message"].is_string(), "{json}");
    (status, json["error"]["code"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn a_panic_gives_500_json_and_the_app_keeps_serving() {
    let app = app();
    let response = app
        .clone()
        .oneshot(get_request("/api/panic"))
        .await
        .unwrap();
    assert_eq!(
        error(response).await,
        (StatusCode::INTERNAL_SERVER_ERROR, "internal".into())
    );
    let response = app.oneshot(get_request("/healthz")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_body_over_1_mib_gets_413_json() {
    let request = |len: usize| {
        Request::post("/api/echo")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(vec![b'x'; len]))
            .unwrap()
    };
    let response = send(request(melodico_server::BODY_LIMIT)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = send(request(melodico_server::BODY_LIMIT + 1)).await;
    assert_eq!(
        error(response).await,
        (StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large".into())
    );
}

#[tokio::test]
async fn an_upload_takes_a_body_up_to_10_mib() {
    let request = |len: usize| {
        Request::post("/api/upload")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(vec![b'x'; len]))
            .unwrap()
    };
    let max = melodico_media::images::playlist::UPLOAD_MAX;
    let response = send(request(max)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = send(request(max + 1)).await;
    assert_eq!(
        error(response).await,
        (StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large".into())
    );
}

#[tokio::test]
async fn router_errors_and_rejections_are_json_with_stable_codes() {
    let response = send(get_request("/api/nothing")).await;
    assert_eq!(
        error(response).await,
        (StatusCode::NOT_FOUND, "not_found".into())
    );

    let response = send(get_request("/api/echo")).await;
    assert_eq!(response.headers()[ALLOW], "POST");
    assert_eq!(
        error(response).await,
        (StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed".into())
    );

    let response = send(
        Request::post("/api/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    let expected = (
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported_media_type".into(),
    );
    assert_eq!(error(response).await, expected);
}

#[tokio::test(start_paused = true)]
async fn a_slow_api_request_times_out_with_504_json() {
    let response = send(get_request("/api/slow")).await;
    assert_eq!(
        error(response).await,
        (StatusCode::GATEWAY_TIMEOUT, "timeout".into())
    );
}

#[tokio::test]
async fn json_is_compressed_audio_and_images_are_not() {
    for (uri, compressed) in [
        ("/api/list", true),
        ("/api/audio", false),
        ("/api/cover", false),
    ] {
        let request = Request::get(uri)
            .header(ACCEPT_ENCODING, "gzip")
            .body(Body::empty())
            .unwrap();
        let response = send(request).await;
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let encoding = response.headers().get(CONTENT_ENCODING);
        assert_eq!(encoding.is_some_and(|e| e == "gzip"), compressed, "{uri}");
    }
}

#[tokio::test]
async fn every_response_carries_a_request_id() {
    let response = send(get_request("/healthz")).await;
    assert_eq!(response.headers()["x-request-id"].len(), 36, "a UUID");
    let request = Request::get("/healthz")
        .header("x-request-id", "abc-123")
        .body(Body::empty())
        .unwrap();
    let response = send(request).await;
    assert_eq!(response.headers()["x-request-id"], "abc-123");
    for odd in [
        String::new(),
        "a".repeat(65),
        "two words".to_owned(),
        "a\"b".to_owned(),
    ] {
        let request = Request::get("/healthz")
            .header("x-request-id", &odd)
            .body(Body::empty())
            .unwrap();
        let id = send(request).await.headers()["x-request-id"].clone();
        assert_eq!(id.len(), 36, "{odd} replaced by a UUID");
    }
}

#[tokio::test]
async fn a_server_error_text_stays_out_of_the_response() {
    let response = send(get_request("/api/fail")).await;
    let body = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["error"]["code"], "internal");
    assert_eq!(json["error"]["message"], "Internal Server Error");
}

//! Security headers on every response, and the CSRF check of `/api`.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use axum::routing::get;
use axum::{Extension, Router};
use melodico_server::Site;
use serde_json::Value;
use tower::ServiceExt;

/// The app at `public_url`, reached from a proxy at 127.0.0.1 that it trusts, with
/// `GET` and `POST /api/echo` and `GET /api/panic`.
fn app(public_url: Option<&str>) -> Router {
    let site = Site {
        public_url: public_url.map(|url| url.parse().unwrap()),
        trusted_proxies: vec!["127.0.0.1/32".parse().unwrap()],
        ..Site::default()
    };
    let api = Router::new()
        .route("/echo", get(|| async { "ok" }).post(|| async { "ok" }))
        .route("/panic", get(|| async { panic!("a bug") }));
    let peer = ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50000)));
    let (streams, uploads, rest) = (Router::new(), Router::new(), Router::new());
    melodico_server::router(api, streams, uploads, rest, Arc::new(site)).layer(Extension(peer))
}

/// The status of `method /api/echo` with `headers`, and its error code if any.
async fn send(app: &Router, method: &str, headers: &[(&str, &str)]) -> (StatusCode, String) {
    let mut request = Request::builder().method(method).uri("/api/echo");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request.body(Body::empty()).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .unwrap();
    let code = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|json| json["error"]["code"].as_str().map(str::to_owned))
        .unwrap_or_default();
    (status, code)
}

const REFUSED: (StatusCode, &str) = (StatusCode::FORBIDDEN, "cross_origin");

#[tokio::test]
async fn every_response_carries_the_security_headers() {
    let app = app(None);
    // Answers, errors, a refused write and a panic alike.
    for (method, uri, status) in [
        ("GET", "/healthz", StatusCode::OK),
        ("GET", "/api/echo", StatusCode::OK),
        ("GET", "/api/nothing", StatusCode::NOT_FOUND),
        ("POST", "/api/echo", StatusCode::FORBIDDEN),
        ("GET", "/api/panic", StatusCode::INTERNAL_SERVER_ERROR),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), status, "{method} {uri}");
        let headers = response.headers();
        assert_eq!(
            headers["content-security-policy"],
            "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; \
             connect-src 'self'; font-src 'self'; style-src 'self' 'unsafe-inline'; \
             object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
            "{uri}"
        );
        assert_eq!(headers["x-content-type-options"], "nosniff", "{uri}");
        assert_eq!(headers["referrer-policy"], "same-origin", "{uri}");
        let permissions = headers["permissions-policy"].to_str().unwrap();
        assert!(permissions.contains("camera=()"), "{uri}: {permissions}");
        assert_eq!(
            headers["cross-origin-opener-policy"], "same-origin",
            "{uri}"
        );
    }
}

#[tokio::test]
async fn a_post_from_another_site_is_refused() {
    let app = app(Some("https://musica.example.org"));
    for headers in [
        &[("origin", "https://evil.example")][..],
        &[
            ("origin", "https://evil.example"),
            ("sec-fetch-site", "cross-site"),
        ],
        &[("origin", "http://musica.example.org")],
        &[("sec-fetch-site", "same-site")],
        &[],
    ] {
        let (status, code) = send(&app, "POST", headers).await;
        assert_eq!((status, code.as_str()), REFUSED, "{headers:?}");
    }
    // Reading is always allowed.
    let (status, _) = send(&app, "GET", &[("origin", "https://evil.example")]).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_post_from_the_site_is_accepted() {
    let app = app(Some("https://musica.example.org"));
    for headers in [
        &[("origin", "https://musica.example.org")][..],
        &[("sec-fetch-site", "same-origin")],
    ] {
        let (status, _) = send(&app, "POST", headers).await;
        assert_eq!(status, StatusCode::OK, "{headers:?}");
    }
}

#[tokio::test]
async fn without_public_url_an_origin_of_the_host_proves_the_site() {
    let app = app(None);
    // Over plain HTTP on the home network browsers send no `Sec-Fetch-Site`, only `Origin`.
    for headers in [
        &[
            ("host", "192.168.1.101:4747"),
            ("origin", "http://192.168.1.101:4747"),
        ][..],
        &[("host", "Musica.lan"), ("origin", "https://musica.lan")],
        &[
            ("host", "nas.local:4747"),
            ("origin", "http://nas.local:4747"),
        ],
        &[("host", "nas:4747"), ("origin", "http://nas:4747")],
        &[("host", "[::1]:4747"), ("origin", "http://[::1]:4747")],
        &[
            ("host", "localhost:4747"),
            ("origin", "http://localhost:4747"),
        ],
        &[
            ("host", "musica.home.arpa"),
            ("origin", "http://musica.home.arpa"),
        ],
        &[("sec-fetch-site", "same-origin")],
    ] {
        let (status, _) = send(&app, "POST", headers).await;
        assert_eq!(status, StatusCode::OK, "{headers:?}");
    }
    for headers in [
        &[
            ("host", "192.168.1.101:4747"),
            ("origin", "http://evil.example"),
        ][..],
        &[
            ("host", "192.168.1.101:4747"),
            ("origin", "http://192.168.1.101:4748"),
        ],
        &[("host", "192.168.1.101:4747"), ("origin", "null")],
        // A public name could be one that DNS rebinding points at the server.
        &[
            ("host", "rebind.example:4747"),
            ("origin", "http://rebind.example:4747"),
        ],
        &[
            ("host", "musica.example.org"),
            ("origin", "http://musica.example.org"),
        ],
        &[("host", "192.168.1.101:4747")],
        &[("origin", "http://192.168.1.101:4747")],
    ] {
        let (status, code) = send(&app, "POST", headers).await;
        assert_eq!((status, code.as_str()), REFUSED, "{headers:?}");
    }
}

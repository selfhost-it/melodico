//! The metrics of the server: what each request records, and the app of `metrics.listen`.

use std::time::Instant;

use axum::Router;
use axum::extract::{MatchedPath, Request, State};
use axum::http::header::CONTENT_TYPE;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use melodico_core::db::Db;
use melodico_core::metrics::{self, metrics};

/// Records each request by its route template, or `unmatched`.
pub(crate) async fn measure(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "unmatched".to_owned(), |path| path.as_str().to_owned());
    let start = Instant::now();
    let response = next.run(request).await;
    let status = response.status().as_u16();
    metrics().http_request(method.as_str(), &route, status, start.elapsed());
    response
}

/// The app of `metrics.listen`: `GET /metrics` and nothing else.
pub fn app(db: Db) -> Router {
    Router::new().route("/metrics", get(scrape)).with_state(db)
}

async fn scrape(State(db): State<Db>) -> impl IntoResponse {
    (
        [(CONTENT_TYPE, metrics::CONTENT_TYPE)],
        metrics().render(&db),
    )
}

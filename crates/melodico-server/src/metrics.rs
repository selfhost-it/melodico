//! The metrics of the server: what each request records, and the app of `metrics.listen`.

pub(crate) mod body;
mod runtime;

use std::time::Instant;

use axum::Router;
use axum::extract::{MatchedPath, OriginalUri, Request, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use melodico_core::db::Db;
use melodico_core::metrics::{self, HandlerEnd, metrics};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

/// Templates on the main listener outside the REST route table.
pub const EXTRA_ROUTES: [&str; 7] = [
    "/healthz",
    "/rest/{method}",
    "/rest/stream",
    "/rest/stream.view",
    "/rest/download",
    "/rest/download.view",
    "/rest/radio/{key}/{station}",
];

pub(crate) fn register_routes(routes: &[crate::routes::Route]) {
    let api = routes.iter().map(|route| format!("/api{}", route.path));
    metrics().http_routes(api.chain(EXTRA_ROUTES.into_iter().map(str::to_owned)));
}

/// Records each request by its route template, or `unmatched`.
pub(crate) async fn measure(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let route = request.extensions().get::<MatchedPath>().cloned();
    let uri = request
        .extensions()
        .get::<OriginalUri>()
        .map_or(request.uri(), |original| &original.0);
    let guard = metrics().handler(uri.path());
    let start = Instant::now();
    let response = next.run(request).await;
    guard.finish(
        if response
            .extensions()
            .get::<crate::error::Panicked>()
            .is_some()
        {
            HandlerEnd::Panic
        } else if matches!(
            response.status(),
            StatusCode::REQUEST_TIMEOUT | StatusCode::GATEWAY_TIMEOUT
        ) {
            HandlerEnd::Timeout
        } else {
            HandlerEnd::Response
        },
    );
    let status = response.status().as_u16();
    let template = route.as_ref().map_or("unmatched", MatchedPath::as_str);
    metrics().http_request(method.as_str(), template, status, start.elapsed());
    response
}

/// Run the timer only while serving a configured metrics listener. On shutdown
/// stop sampling first and let the HTTP server drain outstanding scrapes.
pub async fn serve(
    listener: TcpListener,
    db: Db,
    stopping: CancellationToken,
) -> std::io::Result<()> {
    let server = crate::serve(
        listener,
        app(db),
        stopping.clone().cancelled_owned(),
        crate::GRACE,
    );
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => result,
        () = runtime::sample(&stopping, |delay, missed| metrics().runtime_wakeup(delay, missed)) => server.await,
    }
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

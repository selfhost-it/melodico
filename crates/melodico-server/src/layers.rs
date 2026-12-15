//! The middleware every route shares: client, request id and trace, security headers, metrics,
//! panics, compression, JSON errors.

use std::borrow::Cow;
use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::http::header::CONTENT_TYPE;
use axum::http::{Extensions, HeaderMap, StatusCode, Version};
use axum::middleware::{from_fn, map_request, map_request_with_state, map_response};
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{Predicate, SizeAbove};
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::TraceLayer;
use tracing::Span;

use crate::Site;
use crate::client::{ClientIp, identify};
use crate::error::{json_errors, panic_response};
use crate::metrics::measure;
use crate::security;

const X_REQUEST_ID: &str = "x-request-id";

/// The paths whose next segment is the secret token of a link: the API routes and the pages of the
/// app. The logs show `{token}` in its place.
const TOKEN_PATHS: [&str; 2] = ["/api/password-reset/", "/reset-password/"];

/// Text formats that shrink; audio, images and the rest are already compressed or streamed.
const COMPRESSIBLE: [&str; 5] = [
    "application/json",
    "text/html",
    "text/css",
    "text/javascript",
    "application/javascript",
];

/// `routes` inside the shared middleware. The last layer added is the outermost.
pub fn wrap(routes: Router, site: Arc<Site>) -> Router {
    routes
        .layer(map_response(json_errors))
        .layer(CompressionLayer::new().compress_when(SizeAbove::default().and(compressible)))
        .layer(CatchPanicLayer::custom(panic_response))
        .layer(from_fn(measure))
        .layer(map_response(security::headers))
        .layer(PropagateRequestIdLayer::x_request_id())
        .layer(TraceLayer::new_for_http().make_span_with(span))
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
        .layer(map_request(drop_odd_request_id))
        .layer(map_request_with_state(site, identify))
}

/// Drops a client `x-request-id` that is empty, long or holds odd characters, so a new UUID replaces it:
/// the id goes on every log line of the request.
async fn drop_odd_request_id(mut request: Request) -> Request {
    let odd = request.headers().get(X_REQUEST_ID).is_some_and(|id| {
        id.is_empty()
            || id.len() > 64
            || !id
                .as_bytes()
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(b))
    });
    if odd {
        request.headers_mut().remove(X_REQUEST_ID);
    }
    request
}

/// The span of a request, with the client's IP. It logs the path only, without the token of a
/// link: Subsonic clients send credentials in the query.
fn span(request: &Request) -> Span {
    let client_ip = request
        .extensions()
        .get::<ClientIp>()
        .map(|ip| tracing::field::display(ip.0));
    let id = request
        .headers()
        .get(X_REQUEST_ID)
        .and_then(|id| id.to_str().ok())
        .unwrap_or_default();
    let path = loggable(request.uri().path());
    tracing::info_span!(
        "request",
        method = %request.method(),
        path = &*path,
        request_id = id,
        client_ip,
    )
}

/// `path` with `{token}` in place of the token of a link: whoever reads a token can use the link.
fn loggable(path: &str) -> Cow<'_, str> {
    for prefix in TOKEN_PATHS {
        if let Some(rest) = path.strip_prefix(prefix) {
            let after = rest.find('/').map_or("", |end| &rest[end..]);
            return Cow::Owned(format!("{prefix}{{token}}{after}"));
        }
    }
    Cow::Borrowed(path)
}

fn compressible(_: StatusCode, _: Version, headers: &HeaderMap, _: &Extensions) -> bool {
    let Some(kind) = headers
        .get(CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
    else {
        return false;
    };
    let essence = kind.split(';').next().unwrap_or_default().trim();
    COMPRESSIBLE.iter().any(|c| c.eq_ignore_ascii_case(essence))
}

#[cfg(test)]
mod tests;

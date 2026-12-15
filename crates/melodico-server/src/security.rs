//! Security headers on every response, and the check that a request that changes data on `/api`
//! comes from the site itself (CSRF).

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::{HOST, ORIGIN};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::Site;
use crate::error::ApiError;

/// The Content Security Policy of every response. The pages of the web app add to it the hashes of
/// their inline scripts (`spa`).
pub(crate) const CSP: &str = "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; \
     connect-src 'self'; font-src 'self'; style-src 'self' 'unsafe-inline'; \
     object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

/// The headers of every response that does not set its own.
const HEADERS: [(&str, &str); 5] = [
    ("content-security-policy", CSP),
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "same-origin"),
    (
        "permissions-policy",
        "accelerometer=(), camera=(), geolocation=(), gyroscope=(), magnetometer=(), \
         microphone=(), payment=(), usb=()",
    ),
    ("cross-origin-opener-policy", "same-origin"),
];

/// Middleware: adds the security headers.
pub(crate) async fn headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in HEADERS {
        headers
            .entry(HeaderName::from_static(name))
            .or_insert(HeaderValue::from_static(value));
    }
    response
}

/// Middleware of `/api`: a request with an unsafe method must come from a page of the site, or it
/// gets 403 `cross_origin`. So a page of another site cannot act with the user's cookie. `/rest`
/// (Subsonic) uses no cookie and has no such check.
pub(crate) async fn same_origin(
    State(site): State<Arc<Site>>,
    request: Request,
    next: Next,
) -> Response {
    if request.method().is_safe() || from_the_site(&site, &request) {
        return next.run(request).await;
    }
    cross_origin().into_response()
}

/// The 403 `cross_origin` of a request from another site.
pub(crate) fn cross_origin() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "cross_origin",
        "a request that changes data must come from a page of melodico",
    )
}

/// True when the browser says the request comes from a page of another site, a sibling host too
/// (`Sec-Fetch-Site` other than `same-origin` or `none`), for the few safe requests that change
/// data. Without the header, as from an older browser, it does not tell.
pub(crate) fn from_another_site(headers: &HeaderMap) -> bool {
    headers
        .get("sec-fetch-site")
        .is_some_and(|value| value != "same-origin" && value != "none")
}

/// True with `Sec-Fetch-Site: same-origin`, or with the `Origin` of the site: `public_url`, or
/// without it the `Host` the request went to, when that is a local name. Browsers send
/// `Sec-Fetch-Site` only to a trustworthy origin (HTTPS, localhost): over plain HTTP on the home
/// network only `Origin` tells.
fn from_the_site(site: &Site, request: &Request) -> bool {
    let headers = request.headers();
    if headers
        .get("sec-fetch-site")
        .is_some_and(|value| value == "same-origin")
    {
        return true;
    }
    let Some(origin) = headers.get(ORIGIN).and_then(|origin| origin.to_str().ok()) else {
        return false;
    };
    if let Some(url) = &site.public_url {
        return origin.eq_ignore_ascii_case(&url.origin().ascii_serialization());
    }
    // A page of another site sends its own `Origin`, which a browser never lets it change.
    let host = headers
        .get(HOST)
        .and_then(|host| host.to_str().ok())
        .or_else(|| {
            request
                .uri()
                .authority()
                .map(axum::http::uri::Authority::as_str)
        });
    let address = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    matches!((address, host), (Some(address), Some(host))
        if address.eq_ignore_ascii_case(host) && is_local_name(host))
}

/// True when `host` (a `Host` value, with or without a port) cannot come from public DNS: an IP
/// address, `localhost`, a name of one label or of a local domain. A page that DNS rebinding points
/// at the server has a public name, so its `Origin` equal to the `Host` proves nothing.
fn is_local_name(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => host.rsplit_once(':').map_or(host, |(name, _)| name),
    };
    let name = name.strip_suffix('.').unwrap_or(name).to_ascii_lowercase();
    name.parse::<std::net::IpAddr>().is_ok()
        || name == "localhost"
        || !name.contains('.')
        || [".localhost", ".local", ".lan", ".home.arpa", ".internal"]
            .iter()
            .any(|domain| name.ends_with(domain))
}

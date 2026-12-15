//! The web app (`web/`), embedded in the binary: its files, and `index.html` for every other page,
//! with the cache headers and the Content Security Policy (docs/architecture.md).

use std::fmt::Write;
use std::sync::LazyLock;

use axum::extract::OriginalUri;
use axum::http::header::{ALLOW, CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rust_embed::RustEmbed;
use sha2::{Digest, Sha256};

use crate::security::CSP;

/// The build of the web app: `web/build`, or the folder of `MELODICO_WEB_DIST` (build.rs). A debug build
/// without it serves no pages, so Rust work needs no `pnpm build`; a release build fails without it.
#[derive(RustEmbed)]
#[folder = "$MELODICO_WEB_DIST"]
#[allow_missing = true]
struct Assets;

const INDEX: &str = "index.html";
/// Files whose name holds the hash of their content: they never change.
const IMMUTABLE: &str = "_app/immutable/";
/// The paths of the server: the app never answers them. `/metrics` is served only on its own port.
const SERVER: [&str; 4] = ["/api", "/rest", "/healthz", "/metrics"];

/// The CSP of `index.html`: the server's, with the hashes of its inline scripts.
static INDEX_CSP: LazyLock<Option<HeaderValue>> = LazyLock::new(|| {
    let page = Assets::get(INDEX)?;
    HeaderValue::from_str(&csp(std::str::from_utf8(&page.data).ok()?)).ok()
});

/// The fallback of the router: a file of the app, or `index.html` for a page of the app. 404 for
/// the paths of the server and for a missing file under `/_app/`.
pub(crate) async fn serve(method: Method, OriginalUri(uri): OriginalUri) -> Response {
    let path = uri.path();
    if SERVER.iter().any(|p| {
        path.strip_prefix(p)
            .is_some_and(|r| r.is_empty() || r.starts_with('/'))
    }) {
        return StatusCode::NOT_FOUND.into_response();
    }
    if method != Method::GET && method != Method::HEAD {
        return ([(ALLOW, "GET, HEAD")], StatusCode::METHOD_NOT_ALLOWED).into_response();
    }
    let name = path.trim_start_matches('/');
    let file = (!name.is_empty() && name != INDEX)
        .then(|| Assets::get(name))
        .flatten();
    match file {
        Some(file) => {
            let cache = if name.starts_with(IMMUTABLE) {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            let headers = [
                (CONTENT_TYPE, file.metadata.mimetype()),
                (CACHE_CONTROL, cache),
            ];
            (headers, file.data).into_response()
        }
        None if name.starts_with("_app/") => StatusCode::NOT_FOUND.into_response(),
        None => index(),
    }
}

/// `index.html`, checked again at every visit, with its CSP.
fn index() -> Response {
    let Some(page) = Assets::get(INDEX) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let headers = [
        (CONTENT_TYPE, "text/html; charset=utf-8"),
        (CACHE_CONTROL, "no-cache"),
    ];
    let mut response = (headers, page.data).into_response();
    if let Some(csp) = INDEX_CSP.as_ref() {
        response
            .headers_mut()
            .insert(CONTENT_SECURITY_POLICY, csp.clone());
    }
    response
}

/// The server's CSP for `html`: scripts from the site, and the inline ones of `html` by their
/// SHA-256, as the hash mode of `SvelteKit` allows them.
fn csp(html: &str) -> String {
    let mut policy = format!("{CSP}; script-src 'self'");
    for script in inline_scripts(html) {
        let hash = STANDARD.encode(Sha256::digest(script));
        write!(policy, " 'sha256-{hash}'").expect("a String takes any text");
    }
    policy
}

/// The text of the `<script>` elements of `html` that have no `src`.
fn inline_scripts(html: &str) -> Vec<&str> {
    let mut scripts = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<script") {
        let Some(open) = rest[start..].find('>') else {
            break;
        };
        let tag = &rest[start..start + open];
        let body = &rest[start + open + 1..];
        let Some(end) = body.find("</script>") else {
            break;
        };
        if !tag.contains(" src=") {
            scripts.push(&body[..end]);
        }
        rest = &body[end..];
    }
    scripts
}

#[cfg(test)]
mod tests;

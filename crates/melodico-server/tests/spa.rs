//! The web app at every path outside the server's: cache headers, the CSP of its start script, and
//! 404 where the app does not answer. The app is the build of `web/`: run `pnpm --dir web build` first.

mod common;

use common::TestApp;
use serde_json::Value;

/// The first file under `/_app/immutable/` that `page` links to.
fn immutable_file(page: &str) -> &str {
    let start = page
        .find("/_app/immutable/")
        .expect("index.html links to the files of the app: build web/ first");
    let end = start + page[start..].find(['"', '\'']).unwrap();
    &page[start..end]
}

#[tokio::test]
async fn every_page_of_the_app_is_index_html_checked_at_every_visit() {
    let app = TestApp::start().await;
    for path in ["/", "/index.html", "/album/42", "/reset-password/abc"] {
        let response = app.get(path).await;
        assert_eq!(response.status(), 200, "{path}");
        let headers = response.headers();
        assert_eq!(
            headers["content-type"], "text/html; charset=utf-8",
            "{path}"
        );
        assert_eq!(headers["cache-control"], "no-cache", "{path}");
        let csp = headers["content-security-policy"]
            .to_str()
            .unwrap()
            .to_owned();
        let page = response.text().await.unwrap();
        assert!(page.contains("<title>melodico</title>"), "{path}");
        assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
        // The start script of SvelteKit, by the hash that its meta tag allows too.
        let hashes: Vec<&str> = csp
            .split_whitespace()
            .filter(|token| token.starts_with("'sha256-"))
            .collect();
        assert!(!hashes.is_empty(), "{csp}");
        for hash in hashes {
            assert!(page.contains(hash), "{hash} is not in the meta tag");
        }
    }
    app.stop().await;
}

#[tokio::test]
async fn hashed_files_are_cached_for_good() {
    let app = TestApp::start().await;
    let page = app.get("/").await.text().await.unwrap();
    let file = immutable_file(&page);
    let response = app.get(file).await;
    assert_eq!(response.status(), 200, "{file}");
    assert_eq!(
        response.headers()["cache-control"],
        "public, max-age=31536000, immutable"
    );
    let kind = response.headers()["content-type"].to_str().unwrap();
    assert!(kind.contains("javascript"), "{file}: {kind}");
    app.stop().await;
}

#[tokio::test]
async fn the_app_leaves_alone_the_paths_of_the_server_and_missing_files() {
    let app = TestApp::start().await;
    for path in [
        "/api",
        "/api/nothing",
        "/rest",
        "/healthz/more",
        "/_app/immutable/missing.js",
    ] {
        let response = app.get(path).await;
        assert_eq!(response.status(), 404, "{path}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["code"], "not_found", "{path}");
    }
    let post = app
        .client
        .post(format!("{}/album/42", app.base))
        .send()
        .await
        .unwrap();
    assert_eq!(post.status(), 405);
    assert_eq!(post.headers()["allow"], "GET, HEAD");
    app.stop().await;
}

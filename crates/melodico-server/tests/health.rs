//! The harness at work: `/healthz` over HTTP.

mod common;

use common::TestApp;
use serde_json::Value;

#[tokio::test]
async fn healthz_answers_with_the_version_and_the_app_leaves_no_files() {
    let app = TestApp::start().await;
    let data_dir = app.data_dir().to_path_buf();
    assert!(data_dir.is_dir());

    let response = app.get("/healthz").await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["status"], "ok");
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));

    let base = app.base.clone();
    app.stop().await;
    assert!(!data_dir.exists(), "the data directory is gone");
    let closed = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .get(format!("{base}/healthz"))
        .send()
        .await;
    assert!(closed.is_err(), "nothing listens once stopped");
}

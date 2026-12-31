//! Logical Subsonic errors stay visible even when the HTTP response succeeded.
mod common;
#[path = "common/marker.rs"]
mod marker;

use common::TestApp;
use melodico_core::metrics::metrics;

#[tokio::test]
async fn each_binary_or_envelope_response_counts_once() {
    let app = TestApp::start_without_transcoding().await;
    marker::library(&app).await;
    let (_, client) = app.user("listener", "user").await;
    let (_, key) = app.app_key(&client).await;
    let params = "v=1.16.1&c=private-app";
    let xml = app
        .get(&format!("/rest/ping?{params}&apiKey=private-key"))
        .await;
    assert_eq!(xml.status(), 200);
    assert!(xml.text().await.unwrap().contains(r#"code="44""#));
    let json = app
        .client
        .post(format!("{}/rest/search3.view", app.base))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(format!(
            "{params}&apiKey={key}&f=json&songCount=private-value"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(json.status(), 200);
    let envelope: serde_json::Value = json.json().await.unwrap();
    assert_eq!(envelope["subsonic-response"]["status"], "failed");
    let stream = app
        .get(&format!("/rest/stream?{params}&apiKey={key}&id=tr-1"))
        .await;
    assert_eq!(stream.headers()["content-type"], "audio/flac");
    drop(stream);
    sqlx::query("UPDATE users SET max_quality='128'")
        .execute(app.db.write())
        .await
        .unwrap();
    let denied = app
        .get(&format!(
            "/rest/stream?{params}&apiKey={key}&id=tr-1&f=json"
        ))
        .await;
    assert_eq!(denied.status(), 200);
    let envelope: serde_json::Value = denied.json().await.unwrap();
    assert_eq!(envelope["subsonic-response"]["status"], "failed");
    let text = metrics().render(&app.db);
    assert!(!text.contains("private-") && !text.contains(&key));
    let calls: Vec<_> = text
        .lines()
        .filter(|l| l.starts_with("melodico_subsonic_requests_total"))
        .collect();
    assert_eq!(calls.len(), 4);
    for (operation, result) in [
        ("other", "auth"),
        ("search", "invalid"),
        ("audio", "ok"),
        ("audio", "internal"),
    ] {
        let expected = format!(
            r#"melodico_subsonic_requests_total{{operation="{operation}",result="{result}"}} 1"#
        );
        assert!(calls.contains(&expected.as_str()), "{calls:?}");
    }
}

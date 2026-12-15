//! The routes and the formats of the API of the apps at `/rest`.

mod common;

use common::TestApp;
use serde_json::Value;

/// The parameters of a request of Substreamer, signed in with a new key of a new user.
async fn signed_in(app: &TestApp) -> String {
    let (_, client) = app.user("giulia", "user").await;
    let (_, key) = app.app_key(&client).await;
    format!("v=1.16.1&c=Substreamer&apiKey={key}")
}

/// The `subsonic-response` of `response`, in JSON.
async fn json(response: reqwest::Response) -> Value {
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "application/json");
    let body: Value = response.json().await.unwrap();
    body["subsonic-response"].clone()
}

#[tokio::test]
async fn a_method_answers_with_and_without_view_in_xml_and_json() {
    let app = TestApp::start().await;
    let params = signed_in(&app).await;
    for path in ["/rest/ping", "/rest/ping.view"] {
        let xml = app.get(&format!("{path}?{params}")).await;
        assert_eq!(xml.status(), 200);
        assert_eq!(xml.headers()["content-type"], "text/xml; charset=utf-8");
        let text = xml.text().await.unwrap();
        assert!(text.starts_with("<?xml"), "{text}");
        assert!(text.contains(r#"status="ok""#), "{text}");

        let body = json(app.get(&format!("{path}?{params}&f=json")).await).await;
        assert_eq!(body["status"], "ok");
        assert_eq!(body["version"], "1.16.1");
        assert_eq!(body["type"], "melodico");
        assert_eq!(body["serverVersion"], env!("CARGO_PKG_VERSION"));
        assert_eq!(body["openSubsonic"], true);
    }
    app.stop().await;
}

#[tokio::test]
async fn parameters_come_from_a_posted_form_without_a_csrf_check() {
    let app = TestApp::start().await;
    let params = signed_in(&app).await;
    let response = app
        .client
        .post(app.url("/rest/ping.view"))
        .header("content-type", "application/x-www-form-urlencoded")
        .header("origin", "https://elsewhere.example")
        .body(format!("{params}&f=json"))
        .send()
        .await
        .unwrap();
    assert_eq!(json(response).await["status"], "ok");
    app.stop().await;
}

/// The error of `query` on ping, in JSON: its code and its message.
async fn error_of(app: &TestApp, query: &str) -> (i64, String) {
    let body = json(app.get(&format!("/rest/ping?f=json&{query}")).await).await;
    assert_eq!(body["status"], "failed", "{body}");
    let error = &body["error"];
    (
        error["code"].as_i64().unwrap(),
        error["message"].as_str().unwrap().to_owned(),
    )
}

#[tokio::test]
async fn the_app_and_its_version_are_required_and_checked() {
    let app = TestApp::start().await;
    assert_eq!(error_of(&app, "v=1.16.1").await.0, 10, "no c");
    assert_eq!(error_of(&app, "c=Feishin").await.0, 10, "no v");
    assert_eq!(error_of(&app, "c=Feishin&v=0.9.0").await.0, 20);
    assert_eq!(error_of(&app, "c=Feishin&v=2.0.0").await.0, 30);
    assert_eq!(error_of(&app, "c=Feishin&v=1.17.0").await.0, 30);
    assert_eq!(error_of(&app, "c=Feishin&v=soon").await.0, 0);
    app.stop().await;
}

#[tokio::test]
async fn an_unknown_method_is_an_error_in_xml_by_default() {
    let app = TestApp::start().await;
    let params = signed_in(&app).await;
    let response = app.get(&format!("/rest/getSomething.view?{params}")).await;
    assert_eq!(response.status(), 200);
    let text = response.text().await.unwrap();
    assert!(text.contains(r#"status="failed""#), "{text}");
    assert!(text.contains(r#"<error code="0""#), "{text}");
    app.stop().await;
}

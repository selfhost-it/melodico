//! `GET /api/admin/connections` against the fake provider of `common::idp`: not configured,
//! unreachable, an application that does not exist, and a working one.

mod common;

use common::TestApp;
use common::idp::{self, Idp};
use melodico_server::oidc::Oidc;
use serde_json::{Value, json};

/// The connections as an admin of `app` reads them.
async fn connections(app: &TestApp) -> Value {
    let (_, admin) = app.user("admin", "admin").await;
    let response = admin
        .get(app.url("/api/admin/connections"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let text = response.text().await.unwrap();
    assert!(!text.contains(idp::CLIENT_SECRET), "{text}");
    serde_json::from_str(&text).unwrap()
}

/// The OIDC connection of `app`, the first, with the variables to set.
async fn oidc(app: &TestApp) -> Value {
    let all = connections(app).await;
    let oidc = all[0].clone();
    assert_eq!(oidc["name"], "oidc");
    assert_eq!(
        oidc["variables"],
        json!([
            "MELODICO_PUBLIC_URL",
            "MELODICO_OIDC__ISSUER_URL",
            "MELODICO_OIDC__CLIENT_ID",
            "MELODICO_OIDC__CLIENT_SECRET"
        ])
    );
    oidc
}

/// OIDC with the fake provider's settings, its issuer `issuer`, before discovery.
fn with_issuer(idp: &Idp, issuer: &str) -> Oidc {
    let mut settings = idp.settings();
    settings.issuer_url = issuer.parse().unwrap();
    Oidc::new(settings, idp::CLIENT_SECRET.to_owned())
}

#[tokio::test]
async fn without_oidc_the_connection_is_not_configured() {
    let app = TestApp::start().await;
    let oidc = oidc(&app).await;
    assert_eq!(oidc["state"], "not_configured");
    assert_eq!(oidc["message"], Value::Null);
    app.stop().await;
}

#[tokio::test]
async fn a_provider_that_answers_is_ok() {
    let idp = Idp::start().await;
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let oidc = oidc(&app).await;
    assert_eq!(oidc["state"], "ok", "{oidc}");
    assert_eq!(oidc["message"], Value::Null);
    app.stop().await;
}

#[tokio::test]
async fn an_application_that_does_not_exist_is_an_error_404() {
    let idp = Idp::start().await;
    let issuer = format!("{}application/o/missing/", idp.issuer);
    let app = TestApp::start_oidc(with_issuer(&idp, &issuer)).await;
    let oidc = oidc(&app).await;
    assert_eq!(oidc["state"], "error", "{oidc}");
    let message = oidc["message"].as_str().unwrap();
    assert!(message.starts_with("application not found"), "{message}");
    assert!(
        message.contains("404") && message.contains(&issuer),
        "{message}"
    );
    app.stop().await;
}

#[tokio::test]
async fn a_provider_that_cannot_be_reached_is_an_error() {
    let idp = Idp::start().await;
    // A port that was free a moment ago: nothing answers there.
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let app = TestApp::start_oidc(with_issuer(&idp, &format!("http://{closed}/"))).await;
    let oidc = oidc(&app).await;
    assert_eq!(oidc["state"], "error", "{oidc}");
    let message = oidc["message"].as_str().unwrap();
    assert!(
        message.starts_with(&format!("cannot reach {closed}")),
        "{message}"
    );
    app.stop().await;
}

#[tokio::test]
async fn only_an_admin_reads_the_connections() {
    let app = TestApp::start().await;
    assert_eq!(app.get("/api/admin/connections").await.status(), 401);
    let (_, user) = app.user("giulia", "user").await;
    let refused = user
        .get(app.url("/api/admin/connections"))
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), 403);
    let body: Value = refused.json().await.unwrap();
    assert_eq!(body["error"]["code"], "forbidden", "{body}");
    app.stop().await;
}

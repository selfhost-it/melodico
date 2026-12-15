//! The sign-in of the apps on `/rest`: every mechanism, its errors and its limits.

mod common;

use common::TestApp;
use md5::{Digest, Md5};
use melodico_server::limits::IP_MAX;
use serde_json::Value;

/// The code of the error of ping with `credentials`, sent by Feishin; None if it passes.
async fn error_of(app: &TestApp, credentials: &str) -> Option<i64> {
    let response = app
        .get(&format!(
            "/rest/ping?v=1.16.1&c=Feishin&f=json&{credentials}"
        ))
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    let body = &body["subsonic-response"];
    match body["status"].as_str() {
        Some("ok") => None,
        _ => Some(body["error"]["code"].as_i64().unwrap()),
    }
}

/// Runs `statement` on the user `id`.
async fn update_user(app: &TestApp, statement: &'static str, id: i64) {
    sqlx::query(statement)
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
}

#[tokio::test]
async fn every_mechanism_signs_in_with_the_key_and_records_the_app() {
    let app = TestApp::start().await;
    let (_, client) = app.user("giulia", "user").await;
    let (_, key) = app.app_key(&client).await;
    let salt = "c19b2d";
    let token = hex::encode(Md5::digest(format!("{key}{salt}")));
    let encoded = hex::encode(&key);
    for credentials in [
        format!("apiKey={key}"),
        format!("u=giulia&p={key}"),
        format!("u=Giulia&p=enc:{encoded}"),
        format!("u=giulia&t={token}&s={salt}"),
    ] {
        assert_eq!(error_of(&app, &credentials).await, None, "{credentials}");
    }
    let keys: Vec<Value> = client
        .get(app.url("/api/me/app-keys"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(keys[0]["client"], "Feishin");
    assert_eq!(keys[0]["last_ip"], "127.0.0.1");
    app.stop().await;
}

#[tokio::test]
async fn wrong_or_conflicting_credentials_get_their_error() {
    let app = TestApp::start().await;
    let (_, client) = app.user("giulia", "user").await;
    let (key_id, key) = app.app_key(&client).await;
    let cases = [
        ("u=giulia&p=wrongpassword".to_owned(), 40),
        (format!("u=nobody&p={key}"), 40),
        ("u=giulia&t=0123456789abcdef&s=c19b2d".to_owned(), 40),
        ("apiKey=wrong".to_owned(), 44),
        (format!("apiKey={key}&u=giulia"), 43),
        (format!("apiKey={key}&p={key}"), 43),
        (format!("u=giulia&p={key}&t=00&s=11"), 43),
        (String::new(), 10),
        ("u=giulia".to_owned(), 10),
        ("u=giulia&t=00".to_owned(), 10),
    ];
    for (credentials, code) in cases {
        assert_eq!(
            error_of(&app, &credentials).await,
            Some(code),
            "{credentials}"
        );
    }
    let revoked = client
        .delete(app.url(&format!("/api/me/app-keys/{key_id}")))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(revoked.status(), 204);
    assert_eq!(error_of(&app, &format!("apiKey={key}")).await, Some(44));
    assert_eq!(error_of(&app, &format!("u=giulia&p={key}")).await, Some(40));
    app.stop().await;
}

#[tokio::test]
async fn a_user_without_app_access_or_disabled_is_refused() {
    let app = TestApp::start().await;
    let (id, client) = app.user("marco", "listener").await;
    let (_, key) = app.app_key(&client).await;
    update_user(
        &app,
        r#"UPDATE users SET perm_overrides = '{"app_access": false}' WHERE id = ?"#,
        id,
    )
    .await;
    assert_eq!(error_of(&app, &format!("apiKey={key}")).await, Some(50));
    assert_eq!(error_of(&app, &format!("u=marco&p={key}")).await, Some(50));

    update_user(
        &app,
        "UPDATE users SET perm_overrides = '{}', disabled = 1 WHERE id = ?",
        id,
    )
    .await;
    assert_eq!(error_of(&app, &format!("apiKey={key}")).await, Some(44));
    assert_eq!(error_of(&app, &format!("u=marco&p={key}")).await, Some(40));
    app.stop().await;
}

#[tokio::test]
async fn failures_count_towards_the_limits_until_429() {
    let app = TestApp::start().await;
    let (_, client) = app.user("giulia", "user").await;
    let (_, key) = app.app_key(&client).await;
    for _ in 0..IP_MAX {
        assert_eq!(error_of(&app, "apiKey=wrong").await, Some(44));
    }
    let refused = app.get("/rest/ping?v=1.16.1&c=Feishin&apiKey=wrong").await;
    assert_eq!(refused.status(), 429);
    assert!(refused.headers().contains_key("retry-after"));
    assert_eq!(refused.headers()["content-type"], "text/xml; charset=utf-8");
    let text = refused.text().await.unwrap();
    assert!(text.contains(r#"<error code="0""#), "{text}");
    assert_eq!(
        error_of(&app, &format!("apiKey={key}")).await,
        None,
        "the right key still passes"
    );
    app.stop().await;
}

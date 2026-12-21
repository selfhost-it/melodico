//! The account of the signed-in user: name, email and password; the email changes only for an admin;
//! read-only for a user of OIDC.

mod common;

use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

use common::TestApp;
use melodico_core::password;
use melodico_core::users::{self, NewUser};
use melodico_server::limits::{self, Verdict};
use serde_json::{Value, json};

const PASSWORD: &str = "correct horse battery";
const NEW: &str = "tr0ubadour and more";

/// Creates `username` with `role`, the password [`PASSWORD`] and a session: its id and client.
async fn local_user(app: &TestApp, username: &str, role: &str) -> (i64, reqwest::Client) {
    let hash = password::hash(PASSWORD);
    let user = NewUser {
        username,
        display_name: username,
        role,
        password_hash: Some(&hash),
    };
    let id = users::create(&app.db, user).await.unwrap();
    (id, app.session(id, None, None).await)
}

async fn put(app: &TestApp, client: &reqwest::Client, path: &str, body: &Value) -> (u16, Value) {
    let response = client
        .put(app.url(path))
        .header("sec-fetch-site", "same-origin")
        .json(body)
        .send()
        .await
        .unwrap();
    (response.status().as_u16(), response.json().await.unwrap())
}

async fn me(app: &TestApp, client: &reqwest::Client) -> (u16, Value) {
    let response = client.get(app.url("/api/auth/me")).send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap())
}

async fn stored_hash(app: &TestApp, id: i64) -> Option<String> {
    sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
        .bind(id)
        .fetch_one(app.db.read())
        .await
        .unwrap()
}

#[tokio::test]
async fn an_admin_changes_name_and_email() {
    let app = TestApp::start().await;
    let (id, client) = local_user(&app, "giulia", "admin").await;
    let (_, profile) = me(&app, &client).await;
    let created: i64 = sqlx::query_scalar("SELECT created_at FROM users WHERE id = ?")
        .bind(id)
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(profile["created_at"], created);
    assert_eq!(profile["oidc"], false);
    assert_eq!(profile["local_password"], true);

    let body = json!({ "display_name": "  Giulia Rossi ", "email": "giulia@example.org" });
    let (status, profile) = put(&app, &client, "/api/me/profile", &body).await;
    assert_eq!(status, 200);
    assert_eq!(profile["display_name"], "Giulia Rossi");
    assert_eq!(profile["email"], "giulia@example.org");
    assert_eq!(me(&app, &client).await.1, profile);

    let body = json!({ "display_name": "Giulia", "email": "" });
    let (_, profile) = put(&app, &client, "/api/me/profile", &body).await;
    assert_eq!(profile["email"], Value::Null, "an empty email is no email");

    for bad in [
        json!({ "display_name": "  ", "email": null }),
        json!({ "display_name": "x".repeat(101), "email": null }),
        json!({ "display_name": "Giulia", "email": "giulia" }),
        json!({ "display_name": "Giulia", "email": "a@b@c" }),
        json!({ "display_name": "Giulia", "email": "giulia @example.org" }),
        json!({ "display_name": "Giulia", "email": "@example.org" }),
        json!({ "display_name": "Giulia", "role": "admin" }),
    ] {
        let (status, error) = put(&app, &client, "/api/me/profile", &bad).await;
        assert_eq!(status, 422, "{bad}");
        assert_eq!(error["error"]["code"], "invalid_request", "{bad}");
    }
    assert_eq!(me(&app, &client).await.1["display_name"], "Giulia");
    app.stop().await;
}

#[tokio::test]
async fn only_an_admin_changes_the_own_email() {
    let app = TestApp::start().await;
    let (id, client) = local_user(&app, "giulia", "user").await;
    sqlx::query("UPDATE users SET email = 'giulia@example.org' WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    // The Profile page sends the email as it is with each new name.
    let body = json!({ "display_name": "Giulia Rossi", "email": "giulia@example.org" });
    let (status, profile) = put(&app, &client, "/api/me/profile", &body).await;
    assert_eq!(status, 200);
    assert_eq!(profile["display_name"], "Giulia Rossi");
    for email in [
        json!("mario@example.org"),
        json!("GIULIA@example.org"),
        json!(null),
    ] {
        let body = json!({ "display_name": "Giulia", "email": email });
        let (status, error) = put(&app, &client, "/api/me/profile", &body).await;
        assert_eq!(
            (status, error["error"]["code"].as_str()),
            (403, Some("email_admin_only")),
            "{email}"
        );
    }
    let (_, profile) = me(&app, &client).await;
    assert_eq!(
        (profile["display_name"].clone(), profile["email"].clone()),
        (json!("Giulia Rossi"), json!("giulia@example.org"))
    );
    app.stop().await;
}

#[tokio::test]
async fn the_new_password_needs_the_current_one_and_the_rules() {
    let app = TestApp::start().await;
    let (id, client) = local_user(&app, "giulia.rossi", "user").await;
    let before = stored_hash(&app, id).await;
    for (current, new, code) in [
        ("wrong password", NEW, "wrong_password"),
        (PASSWORD, "short", "weak_password"),
        (PASSWORD, "GIULIA.Rossi", "weak_password"),
    ] {
        let body = json!({ "current": current, "new": new });
        let (status, error) = put(&app, &client, "/api/me/password", &body).await;
        let expected = if code == "wrong_password" { 403 } else { 422 };
        assert_eq!(
            (status, error["error"]["code"].as_str()),
            (expected, Some(code))
        );
    }
    let (status, _) = put(
        &app,
        &client,
        "/api/me/password",
        &json!({ "current": PASSWORD, "new": "x".repeat(129) }),
    )
    .await;
    assert_eq!(status, 422);
    assert_eq!(stored_hash(&app, id).await, before, "nothing changed");

    let (status, body) = put(
        &app,
        &client,
        "/api/me/password",
        &json!({ "current": PASSWORD, "new": NEW }),
    )
    .await;
    assert_eq!((status, body), (200, json!({ "revoked": 0 })));
    let hash = stored_hash(&app, id).await.unwrap();
    assert_ne!(
        password::verify(NEW, Some(hash.as_str())),
        password::Verified::Wrong
    );
    assert_eq!(
        password::verify(PASSWORD, Some(hash.as_str())),
        password::Verified::Wrong
    );
    assert_eq!(me(&app, &client).await.0, 200, "the session stays");
    app.stop().await;
}

#[tokio::test]
async fn a_wrong_current_password_counts_as_a_failed_sign_in() {
    let app = TestApp::start().await;
    let (_, client) = local_user(&app, "giulia", "user").await;
    let wrong = json!({ "current": "wrong password", "new": NEW });
    for _ in 0..limits::USER_FREE {
        assert_eq!(put(&app, &client, "/api/me/password", &wrong).await.0, 403);
    }
    let start = Instant::now();
    let right = json!({ "current": PASSWORD, "new": NEW });
    assert_eq!(put(&app, &client, "/api/me/password", &right).await.0, 200);
    assert!(
        start.elapsed() >= limits::FIRST_DELAY,
        "the change waits like a sign-in: {:?}",
        start.elapsed()
    );
    let localhost = IpAddr::V4(Ipv4Addr::LOCALHOST);
    assert_eq!(
        app.limits.check(localhost, "giulia"),
        Verdict::Wait(Duration::ZERO),
        "the change cleared the failures of the username"
    );
    app.stop().await;
}

#[tokio::test]
async fn an_address_with_too_many_failures_cannot_change_the_password() {
    let app = TestApp::start().await;
    let (id, client) = local_user(&app, "giulia", "user").await;
    let before = stored_hash(&app, id).await;
    let wrong = json!({ "current": "wrong password", "new": NEW });
    for _ in 0..limits::USER_FREE {
        assert_eq!(put(&app, &client, "/api/me/password", &wrong).await.0, 403);
    }
    // The wrong current passwords count for the address too: sign-ins fill the rest.
    for n in limits::USER_FREE..limits::IP_MAX {
        let body = json!({ "username": format!("user{n}"), "password": "wrong password" });
        let response = app
            .client
            .post(app.url("/api/auth/login"))
            .header("sec-fetch-site", "same-origin")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401);
    }
    let right = json!({ "current": PASSWORD, "new": NEW });
    let (status, error) = put(&app, &client, "/api/me/password", &right).await;
    assert_eq!(
        (status, error["error"]["code"].as_str()),
        (429, Some("too_many_attempts"))
    );
    assert_eq!(stored_hash(&app, id).await, before, "nothing changed");
    app.stop().await;
}

#[tokio::test]
async fn a_new_password_can_end_the_other_sessions() {
    let app = TestApp::start().await;
    let (id, laptop) = local_user(&app, "giulia", "user").await;
    let phone = app.session(id, None, None).await;
    let tablet = app.session(id, None, None).await;
    let body = json!({ "current": PASSWORD, "new": NEW, "revoke_others": true });
    let (status, body) = put(&app, &laptop, "/api/me/password", &body).await;
    assert_eq!((status, body), (200, json!({ "revoked": 2 })));
    assert_eq!(me(&app, &phone).await.0, 401);
    assert_eq!(me(&app, &tablet).await.0, 401);
    assert_eq!(me(&app, &laptop).await.0, 200);
    app.stop().await;
}

#[tokio::test]
async fn the_provider_manages_the_account_of_an_oidc_user() {
    let app = TestApp::start().await;
    let (id, client) = app.user("giulia", "user").await;
    sqlx::query("UPDATE users SET oidc_issuer = 'https://auth.example', oidc_subject = 'abc', email = 'g@example.org' WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let (_, profile) = me(&app, &client).await;
    assert_eq!(
        (profile["oidc"].clone(), profile["local_password"].clone()),
        (json!(true), json!(false))
    );

    let body = json!({ "display_name": "Other", "email": "other@example.org" });
    let (status, error) = put(&app, &client, "/api/me/profile", &body).await;
    assert_eq!(
        (status, error["error"]["code"].as_str()),
        (403, Some("managed_by_oidc"))
    );
    let body = json!({ "current": PASSWORD, "new": NEW });
    let (status, error) = put(&app, &client, "/api/me/password", &body).await;
    assert_eq!(
        (status, error["error"]["code"].as_str()),
        (403, Some("managed_by_oidc"))
    );
    let (_, profile) = me(&app, &client).await;
    assert_eq!(
        (profile["display_name"].clone(), profile["email"].clone()),
        (json!("giulia"), json!("g@example.org"))
    );
    app.stop().await;
}

#[tokio::test]
async fn the_account_needs_a_signed_in_user() {
    let app = TestApp::start().await;
    let body = json!({ "display_name": "x", "email": null });
    assert_eq!(
        put(&app, &app.client, "/api/me/profile", &body).await.0,
        401
    );
    let body = json!({ "current": PASSWORD, "new": NEW });
    assert_eq!(
        put(&app, &app.client, "/api/me/password", &body).await.0,
        401
    );
    app.stop().await;
}

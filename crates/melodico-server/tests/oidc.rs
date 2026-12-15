//! Sign-in through OIDC against the fake provider of `common::idp`: authorization code with PKCE,
//! state and nonce, and what happens when one of them is wrong. The users are in `oidc_users.rs`.

mod common;

use std::collections::HashMap;

use axum::http::header::SET_COOKIE;
use common::TestApp;
use common::idp::{self, Idp, Quirk, browser, finish, location, to_callback};
use melodico_server::oidc::Oidc;
use serde_json::{Value, json};
use url::Url;

/// melodico with `idp`, and the account of `mario` that an admin created.
async fn app_of(idp: &Idp) -> TestApp {
    let app = TestApp::start_oidc(idp.oidc().await).await;
    idp::account(&app.db, "mario", "user", None).await;
    app
}

/// Signs in with `browser` at `app`: where melodico sends the browser at the end.
async fn sign_in(app: &TestApp, browser: &reqwest::Client) -> String {
    let callback = to_callback(browser, &app.url("/api/auth/oidc/start")).await;
    finish(browser, callback).await
}

async fn me(app: &TestApp, browser: &reqwest::Client) -> reqwest::Response {
    browser.get(app.url("/api/auth/me")).send().await.unwrap()
}

const FAILED: &str = "/login?oidc_error=oidc_failed";

#[tokio::test]
async fn a_user_signs_in_with_pkce_state_and_nonce() {
    let idp = Idp::start().await;
    let app = app_of(&idp).await;
    let browser = browser();
    let start = browser
        .get(app.url("/api/auth/oidc/start"))
        .send()
        .await
        .unwrap();
    let cookie = start.headers()[SET_COOKIE].to_str().unwrap().to_owned();
    assert!(cookie.starts_with("melodico_oidc="), "{cookie}");
    assert!(cookie.contains("; HttpOnly; SameSite=Lax"), "{cookie}");
    let to_provider: Url = location(&start).parse().unwrap();
    assert!(
        to_provider
            .as_str()
            .starts_with(&format!("{}authorize?", idp.issuer))
    );
    let query: HashMap<String, String> = to_provider.query_pairs().into_owned().collect();
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(query["code_challenge"].len(), 43, "base64url of a SHA-256");
    assert!(query["state"].len() >= 16 && query["nonce"].len() >= 16);
    assert_eq!(query["redirect_uri"], app.url("/api/auth/oidc/callback"));
    assert_eq!(query["scope"], "openid profile email");
    let back = browser.get(to_provider).send().await.unwrap();
    let landing = finish(&browser, location(&back).parse().unwrap()).await;
    assert_eq!(landing, "/");
    let profile: Value = me(&app, &browser).await.json().await.unwrap();
    assert_eq!(profile["username"], "mario");
    assert_eq!(profile["display_name"], "mario (Authentik)");
    assert_eq!(profile["email"], "mario@example.org");
    assert_eq!(profile["role"], "user");
    assert_eq!(profile["oidc"], true);
    assert_eq!(profile["local_password"], false);
    let devices: Value = browser
        .get(app.url("/api/me/sessions"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(devices[0]["auth_method"], "oidc");
    app.stop().await;
}

#[tokio::test]
async fn the_user_lands_on_the_page_asked_for_and_only_on_this_site() {
    let idp = Idp::start().await;
    let app = app_of(&idp).await;
    for (next, landing) in [
        ("%2Fartists%3Fsort%3Dname", "/artists?sort=name"),
        ("%2F%2Fevil.example", "/"),
        ("%2F%5Cevil.example", "/"),
        ("%2F%09%2Fevil.example", "/"),
        ("https%3A%2F%2Fevil.example%2F", "/"),
    ] {
        let browser = browser();
        let start = app.url(&format!("/api/auth/oidc/start?next={next}"));
        let callback = to_callback(&browser, &start).await;
        assert_eq!(finish(&browser, callback).await, landing, "{next}");
    }
    app.stop().await;
}

#[tokio::test]
async fn a_wrong_state_signs_no_one_in() {
    let idp = Idp::start().await;
    let app = app_of(&idp).await;
    let browser = browser();
    let mut callback = to_callback(&browser, &app.url("/api/auth/oidc/start")).await;
    let code = callback
        .query_pairs()
        .find(|(name, _)| name == "code")
        .unwrap()
        .1
        .into_owned();
    callback
        .query_pairs_mut()
        .clear()
        .append_pair("code", &code)
        .append_pair("state", "forged");
    assert_eq!(finish(&browser, callback).await, FAILED);
    assert_eq!(me(&app, &browser).await.status(), 401);
    app.stop().await;
}

#[tokio::test]
async fn a_wrong_nonce_or_audience_signs_no_one_in() {
    let idp = Idp::start().await;
    let app = app_of(&idp).await;
    for quirk in [Quirk::WrongNonce, Quirk::WrongAudience] {
        idp.set_quirk(quirk);
        let browser = browser();
        assert_eq!(sign_in(&app, &browser).await, FAILED, "{quirk:?}");
        assert_eq!(me(&app, &browser).await.status(), 401, "{quirk:?}");
    }
    app.stop().await;
}

#[tokio::test]
async fn a_callback_without_its_cookie_or_a_second_time_fails() {
    let idp = Idp::start().await;
    let app = app_of(&idp).await;
    let browser = browser();
    let callback = to_callback(&browser, &app.url("/api/auth/oidc/start")).await;
    // Another browser: the cookie of the sign-in stays with the first.
    let other = idp::browser();
    assert_eq!(finish(&other, callback.clone()).await, FAILED);
    assert_eq!(finish(&browser, callback.clone()).await, "/");
    // The callback removed the cookie, and the code is spent.
    assert_eq!(finish(&browser, callback).await, FAILED);
    app.stop().await;
}

#[tokio::test]
async fn a_refusal_of_the_provider_is_told_apart() {
    let idp = Idp::start().await;
    idp.set_quirk(Quirk::Deny);
    let app = app_of(&idp).await;
    let browser = browser();
    assert_eq!(
        sign_in(&app, &browser).await,
        "/login?oidc_error=oidc_denied"
    );
    app.stop().await;
}

#[tokio::test]
async fn the_email_may_come_from_userinfo() {
    let idp = Idp::start().await;
    idp.set_quirk(Quirk::EmailOnlyInUserinfo);
    let app = app_of(&idp).await;
    let browser = browser();
    assert_eq!(sign_in(&app, &browser).await, "/");
    let profile: Value = me(&app, &browser).await.json().await.unwrap();
    assert_eq!(profile["username"], "mario");
    app.stop().await;
}

#[tokio::test]
async fn the_sign_in_page_learns_the_provider_once_it_is_found() {
    let idp = Idp::start().await;
    let app = app_of(&idp).await;
    let info: Value = app.get("/api/server/info").await.json().await.unwrap();
    assert_eq!(info["oidc"], json!({ "display_name": "Authentik" }));
    app.stop().await;

    // Configured, but discovery has not found the provider yet.
    let waiting = Oidc::new(idp.settings(), idp::CLIENT_SECRET.to_owned());
    let app = TestApp::start_oidc(waiting).await;
    let info: Value = app.get("/api/server/info").await.json().await.unwrap();
    assert_eq!(info["oidc"], Value::Null);
    let browser = browser();
    let start = browser
        .get(app.url("/api/auth/oidc/start"))
        .send()
        .await
        .unwrap();
    assert_eq!(location(&start), "/login?oidc_error=oidc_unavailable");
    app.stop().await;

    // Not configured.
    let app = TestApp::start().await;
    let start = app.get("/api/auth/oidc/start").await;
    assert_eq!(start.status(), 404);
    app.stop().await;
}

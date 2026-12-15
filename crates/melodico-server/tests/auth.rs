//! Sign-in with a password, the session cookie, sign-out.

mod common;

use std::sync::Arc;
use std::time::Duration;

use argon2::{Algorithm, Argon2, Params, PasswordHasher, Version};
use common::{TestApp, client, now};
use melodico_core::password;
use melodico_core::sessions::{IDLE_FOR, REMEMBER_FOR};
use melodico_core::users::{self, NewUser};
use melodico_server::Site;
use reqwest::cookie::Jar;
use serde_json::{Value, json};

const PASSWORD: &str = "correct horse battery";

/// Creates `username` with `role` and `hash`; its id.
async fn create(app: &TestApp, username: &str, role: &str, hash: Option<&str>) -> i64 {
    let user = NewUser {
        username,
        display_name: username,
        role,
        password_hash: hash,
    };
    users::create(&app.db, user).await.unwrap()
}

/// A hash of `password` with weaker parameters than today's.
fn old_hash(password: &str) -> String {
    let params = Params::new(8 * 1024, 1, 1, None).unwrap();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password(password.as_bytes())
        .unwrap()
        .to_string()
}

/// A client of its own, with an empty cookie jar.
fn browser() -> reqwest::Client {
    client(Arc::new(Jar::default()))
}

/// Signs in from a page of the app.
async fn login(
    app: &TestApp,
    client: &reqwest::Client,
    username: &str,
    password: &str,
    remember: bool,
) -> reqwest::Response {
    client
        .post(app.url("/api/auth/login"))
        .header("sec-fetch-site", "same-origin")
        .header(
            "user-agent",
            "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
        )
        .json(&json!({ "username": username, "password": password, "remember": remember }))
        .send()
        .await
        .unwrap()
}

fn set_cookie(response: &reqwest::Response) -> String {
    response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .to_owned()
}

/// `expires_at - created_at` and `last_seen_at` of the sessions of `user_id`.
async fn sessions(app: &TestApp, user_id: i64) -> Vec<(i64, i64)> {
    sqlx::query_as("SELECT expires_at - created_at, last_seen_at FROM sessions WHERE user_id = ?")
        .bind(user_id)
        .fetch_all(app.db.read())
        .await
        .unwrap()
}

async fn sql(app: &TestApp, query: &str) {
    sqlx::query(sqlx::AssertSqlSafe(query.to_owned()))
        .execute(app.db.write())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_sign_in_gives_a_session_cookie_for_the_browser_session() {
    let app = TestApp::start().await;
    let id = create(&app, "giulia", "admin", Some(&password::hash(PASSWORD))).await;
    let browser = browser();
    assert_eq!(
        browser
            .get(app.url("/api/auth/me"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );

    let response = login(&app, &browser, "Giulia", PASSWORD, false).await;
    assert_eq!(response.status(), 200);
    let cookie = set_cookie(&response);
    assert!(cookie.starts_with("melodico_session="), "{cookie}");
    assert!(
        cookie.ends_with("; Path=/; HttpOnly; SameSite=Lax"),
        "{cookie}"
    );
    assert!(
        !cookie.contains("Max-Age"),
        "a cookie of the browser session: {cookie}"
    );
    let token = cookie
        .split(';')
        .next()
        .unwrap()
        .trim_start_matches("melodico_session=");
    assert_eq!(token.len(), 43, "32 bytes in base64url");
    let profile: Value = response.json().await.unwrap();
    assert_eq!(profile["username"], "giulia");
    assert_eq!(profile["role"], "admin");

    let me: Value = browser
        .get(app.url("/api/auth/me"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(me["id"], id);
    assert_eq!(sessions(&app, id).await[0].0, IDLE_FOR);
    let stored: Option<String> = sqlx::query_scalar("SELECT id FROM sessions WHERE user_id = ?")
        .bind(id)
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_ne!(
        stored.as_deref(),
        Some(token),
        "only the hash of the token is stored"
    );
    let (last_login, agent): (Option<i64>, Option<String>) = sqlx::query_as(
        "SELECT u.last_login_at, s.user_agent FROM users u JOIN sessions s ON s.user_id = u.id",
    )
    .fetch_one(app.db.read())
    .await
    .unwrap();
    assert!(last_login.is_some());
    assert!(agent.unwrap().contains("Firefox"));
    app.stop().await;
}

#[tokio::test]
async fn remember_this_device_keeps_the_cookie_for_90_days() {
    let app = TestApp::start().await;
    let id = create(&app, "giulia", "user", Some(&password::hash(PASSWORD))).await;
    let response = login(&app, &browser(), "giulia", PASSWORD, true).await;
    assert_eq!(response.status(), 200);
    assert!(set_cookie(&response).contains("; Max-Age=7776000;"));
    assert_eq!(sessions(&app, id).await[0].0, REMEMBER_FOR);
    app.stop().await;
}

#[tokio::test]
async fn the_cookie_is_secure_over_https() {
    let site = Site {
        public_url: Some("https://musica.example".parse().unwrap()),
        ..Site::default()
    };
    let app = TestApp::start_with(site).await;
    create(&app, "giulia", "user", Some(&password::hash(PASSWORD))).await;
    let response = login(&app, &browser(), "giulia", PASSWORD, false).await;
    assert!(set_cookie(&response).ends_with("; Secure"));
    app.stop().await;
}

#[tokio::test]
async fn every_refusal_gets_the_same_answer() {
    let app = TestApp::start().await;
    let hash = password::hash(PASSWORD);
    create(&app, "giulia", "user", Some(&hash)).await;
    create(&app, "oidc", "user", None).await;
    let disabled = create(&app, "marco", "user", Some(&hash)).await;
    sql(
        &app,
        &format!("UPDATE users SET disabled = 1 WHERE id = {disabled}"),
    )
    .await;
    let mut answers = Vec::new();
    for (username, password) in [
        ("giulia", "wrong password"),
        ("nobody", PASSWORD),
        ("oidc", PASSWORD),
        ("marco", PASSWORD),
    ] {
        let response = login(&app, &browser(), username, password, false).await;
        assert!(response.headers().get("set-cookie").is_none());
        answers.push((response.status(), response.text().await.unwrap()));
    }
    assert_eq!(answers[0].0, 401);
    assert!(
        answers[0].1.contains("invalid_credentials"),
        "{}",
        answers[0].1
    );
    assert!(
        answers.iter().all(|answer| *answer == answers[0]),
        "{answers:?}"
    );
    app.stop().await;
}

#[tokio::test]
async fn a_sign_out_ends_the_session_and_its_event_streams() {
    let app = TestApp::start().await;
    let id = create(&app, "giulia", "user", Some(&password::hash(PASSWORD))).await;
    let browser = browser();
    login(&app, &browser, "giulia", PASSWORD, true).await;
    let mut stream = browser.get(app.url("/api/events")).send().await.unwrap();
    assert_eq!(stream.status(), 200);

    let response = browser
        .post(app.url("/api/auth/logout"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 204);
    assert!(set_cookie(&response).starts_with("melodico_session=; Max-Age=0;"));
    assert_eq!(sessions(&app, id).await, Vec::<(i64, i64)>::new());
    assert_eq!(
        browser
            .get(app.url("/api/auth/me"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let end = tokio::time::timeout(Duration::from_secs(5), async {
        while stream.chunk().await.unwrap().is_some() {}
    })
    .await;
    assert!(end.is_ok(), "the event stream ends");
    app.stop().await;
}

#[tokio::test]
async fn a_session_expires_and_slides_with_use() {
    let app = TestApp::start().await;
    let id = create(&app, "giulia", "user", Some(&password::hash(PASSWORD))).await;
    let browser = browser();
    login(&app, &browser, "giulia", PASSWORD, true).await;

    // Used two minutes ago: this request records the use, and the cookie slides.
    sql(
        &app,
        "UPDATE sessions SET last_seen_at = last_seen_at - 120",
    )
    .await;
    let response = browser.get(app.url("/api/auth/me")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert!(set_cookie(&response).contains("; Max-Age=7776000;"));
    let (_, seen) = sessions(&app, id).await[0];
    assert!(seen >= now() - 5, "{seen}");
    // Used a moment ago: nothing to record.
    let response = browser.get(app.url("/api/auth/me")).send().await.unwrap();
    assert!(response.headers().get("set-cookie").is_none());

    sql(&app, "UPDATE sessions SET expires_at = unixepoch() - 1").await;
    assert_eq!(
        browser
            .get(app.url("/api/auth/me"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    app.stop().await;
}

#[tokio::test]
async fn a_disabled_user_loses_the_sessions() {
    let app = TestApp::start().await;
    let (id, browser) = app.user("giulia", "user").await;
    assert_eq!(
        browser
            .get(app.url("/api/auth/me"))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    sql(
        &app,
        &format!("UPDATE users SET disabled = 1 WHERE id = {id}"),
    )
    .await;
    assert_eq!(
        browser
            .get(app.url("/api/auth/me"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    app.stop().await;
}

#[tokio::test]
async fn a_hash_with_old_parameters_is_replaced_at_sign_in() {
    let app = TestApp::start().await;
    let id = create(&app, "giulia", "user", Some(&old_hash(PASSWORD))).await;
    assert_eq!(
        login(&app, &browser(), "giulia", PASSWORD, false)
            .await
            .status(),
        200
    );
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
        .bind(id)
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert!(
        hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
        "{hash}"
    );
    app.stop().await;
}

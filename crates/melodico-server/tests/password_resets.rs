//! Links to choose a new password: an admin creates one, the user sets the password once, and every
//! session of the user ends.

mod common;

use std::net::{IpAddr, Ipv4Addr};

use common::TestApp;
use melodico_server::Site;
use reqwest::Method;
use serde_json::{Value, json};

const PASSWORD: &str = "correct horse battery";

/// `method path` from a page of the app with the cookies of `client`, with `body` as JSON.
async fn send(
    app: &TestApp,
    client: &reqwest::Client,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> reqwest::Response {
    let request = client
        .request(method, app.url(path))
        .header("sec-fetch-site", "same-origin");
    let request = match body {
        Some(body) => request.json(&body),
        None => request,
    };
    request.send().await.unwrap()
}

async fn status_and_code(response: reqwest::Response) -> (u16, String) {
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap();
    let code = body["error"]["code"].as_str().unwrap_or_default();
    (status, code.to_owned())
}

/// A new link for the user `id`, created by `admin`: its token.
async fn link(app: &TestApp, admin: &reqwest::Client, id: i64) -> String {
    let path = format!("/api/admin/users/{id}/password-reset");
    let response = send(app, admin, Method::POST, &path, None).await;
    assert_eq!(response.status(), 201);
    let created: Value = response.json().await.unwrap();
    let link = created["link"].as_str().unwrap();
    link.strip_prefix("/reset-password/").unwrap().to_owned()
}

async fn show(app: &TestApp, token: &str) -> reqwest::Response {
    let path = format!("/api/password-reset/{token}");
    send(app, &app.client, Method::GET, &path, None).await
}

async fn set(app: &TestApp, token: &str, password: &str) -> reqwest::Response {
    let path = format!("/api/password-reset/{token}");
    let body = json!({ "password": password });
    send(app, &app.client, Method::POST, &path, Some(body)).await
}

async fn me(app: &TestApp, client: &reqwest::Client) -> u16 {
    let response = send(app, client, Method::GET, "/api/auth/me", None).await;
    response.status().as_u16()
}

#[tokio::test]
async fn a_link_sets_the_password_once_and_ends_every_session() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("giulia", "admin").await;
    let (marco, laptop) = app.user("marco", "user").await;
    let phone = app.session(marco, None, None).await;
    let token = link(&app, &admin, marco).await;

    let shown: Value = show(&app, &token).await.json().await.unwrap();
    assert_eq!(shown["username"], "marco");
    assert!(shown["expires_at"].as_i64().unwrap() > common::now() + 23 * 3600);

    let weak = set(&app, &token, "marco").await;
    assert_eq!(status_and_code(weak).await, (422, "weak_password".into()));
    assert_eq!(set(&app, &token, PASSWORD).await.status(), 204);
    assert_eq!(me(&app, &laptop).await, 401);
    assert_eq!(me(&app, &phone).await, 401);
    assert_eq!(
        me(&app, &admin).await,
        200,
        "only the sessions of the user end"
    );

    let login = json!({ "username": "marco", "password": PASSWORD });
    let signed_in = send(
        &app,
        &app.client,
        Method::POST,
        "/api/auth/login",
        Some(login),
    )
    .await;
    assert_eq!(signed_in.status(), 200);

    assert_eq!(
        status_and_code(show(&app, &token).await).await,
        (410, "link_used".into())
    );
    let again = set(&app, &token, "another long password").await;
    assert_eq!(status_and_code(again).await, (410, "link_used".into()));
    app.stop().await;
}

#[tokio::test]
async fn an_expired_link_does_not_work() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("giulia", "admin").await;
    let (marco, laptop) = app.user("marco", "user").await;
    let token = link(&app, &admin, marco).await;
    sqlx::query("UPDATE password_resets SET expires_at = unixepoch() - 1")
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(
        status_and_code(show(&app, &token).await).await,
        (410, "link_expired".into())
    );
    let late = set(&app, &token, PASSWORD).await;
    assert_eq!(status_and_code(late).await, (410, "link_expired".into()));
    assert_eq!(me(&app, &laptop).await, 200);
    app.stop().await;
}

#[tokio::test]
async fn a_new_link_replaces_the_old_one() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("giulia", "admin").await;
    let (marco, _) = app.user("marco", "user").await;
    let old = link(&app, &admin, marco).await;
    let new = link(&app, &admin, marco).await;
    assert_eq!(
        status_and_code(show(&app, &old).await).await,
        (404, "link_not_found".into())
    );
    assert_eq!(set(&app, &new, PASSWORD).await.status(), 204);
    app.stop().await;
}

#[tokio::test]
async fn a_user_of_oidc_only_gets_no_link() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("giulia", "admin").await;
    let (marco, _) = app.user("marco", "user").await;
    let token = link(&app, &admin, marco).await;
    sqlx::query("UPDATE users SET oidc_issuer = 'https://sso', oidc_subject = 's' WHERE id = ?")
        .bind(marco)
        .execute(app.db.write())
        .await
        .unwrap();
    let path = format!("/api/admin/users/{marco}/password-reset");
    let refused = send(&app, &admin, Method::POST, &path, None).await;
    assert_eq!(
        status_and_code(refused).await,
        (403, "managed_by_oidc".into())
    );
    let earlier = set(&app, &token, PASSWORD).await;
    assert_eq!(
        status_and_code(earlier).await,
        (403, "managed_by_oidc".into())
    );

    let unknown = send(
        &app,
        &admin,
        Method::POST,
        "/api/admin/users/999/password-reset",
        None,
    )
    .await;
    assert_eq!(status_and_code(unknown).await, (404, "not_found".into()));
    app.stop().await;
}

#[tokio::test]
async fn the_link_is_under_the_public_url() {
    let site = Site {
        public_url: Some("https://musica.example.org".parse().unwrap()),
        ..Site::default()
    };
    let app = TestApp::start_with(site).await;
    let (_, admin) = app.user("giulia", "admin").await;
    let (marco, _) = app.user("marco", "user").await;
    let path = format!("/api/admin/users/{marco}/password-reset");
    let created: Value = send(&app, &admin, Method::POST, &path, None)
        .await
        .json()
        .await
        .unwrap();
    let link = created["link"].as_str().unwrap();
    assert!(
        link.starts_with("https://musica.example.org/reset-password/"),
        "{link}"
    );
    app.stop().await;
}

#[tokio::test]
async fn failed_uses_of_links_count_towards_the_limits() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("giulia", "admin").await;
    let (marco, _) = app.user("marco", "user").await;
    let token = link(&app, &admin, marco).await;
    let here = IpAddr::V4(Ipv4Addr::LOCALHOST);
    for n in 0..melodico_server::limits::IP_MAX {
        app.links.check(here, &format!("elsewhere{n}"));
    }
    for refused in [show(&app, &token).await, set(&app, &token, PASSWORD).await] {
        assert_eq!(refused.status(), 429);
        assert!(refused.headers().contains_key("retry-after"));
    }
    app.stop().await;
}

#[tokio::test]
async fn the_failures_of_an_address_do_not_slow_down_the_others() {
    let site = Site {
        trusted_proxies: vec!["127.0.0.1/32".parse().unwrap()],
        ..Site::default()
    };
    let app = TestApp::start_with(site).await;
    let (_, admin) = app.user("giulia", "admin").await;
    let (marco, _) = app.user("marco", "user").await;
    let token = link(&app, &admin, marco).await;
    let from = |client: &str, token: &str| {
        app.client
            .get(app.url(&format!("/api/password-reset/{token}")))
            .header("x-forwarded-for", client)
            .send()
    };
    for _ in 0..melodico_server::limits::USER_FREE {
        let failed = from("203.0.113.9", "7Q2K-9XRM-wrong").await.unwrap();
        assert_eq!(failed.status(), 404);
    }
    let started = std::time::Instant::now();
    let shown = from("198.51.100.7", &token).await.unwrap();
    assert_eq!(shown.status(), 200);
    assert!(started.elapsed() < melodico_server::limits::FIRST_DELAY);
    app.stop().await;
}

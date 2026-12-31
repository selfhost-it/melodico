//! Exercise independent web, session, OIDC and Subsonic decisions.
mod common;

use common::TestApp;
use melodico_core::metrics::metrics;
use melodico_core::password;
use melodico_core::users::{self, NewUser};
use melodico_server::limits::IP_MAX;
use serde_json::json;

#[tokio::test]
async fn separate_local_rejections_expired_sessions_and_unavailable_oidc() {
    let app = TestApp::start().await;
    let username = "private-user";
    let password = "private-password";
    let user = NewUser {
        username,
        display_name: username,
        role: "user",
        password_hash: Some(&password::hash(password)),
    };
    users::create(&app.db, user).await.unwrap();
    let login = |name: &str| {
        app.client
            .post(app.url("/api/auth/login"))
            .header("sec-fetch-site", "same-origin")
            .json(&json!({"username":name, "password":password}))
            .send()
    };
    assert_eq!(login("private-wrong").await.unwrap().status(), 401);
    assert_eq!(login(username).await.unwrap().status(), 200);
    assert_eq!(app.get("/api/auth/me").await.status(), 200);
    sqlx::query("UPDATE sessions SET expires_at = unixepoch() - 1")
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(app.get("/api/auth/me").await.status(), 401);
    assert_eq!(app.get("/api/auth/oidc/start").await.status(), 404);

    let ip = "127.0.0.1".parse().unwrap();
    for n in 0..IP_MAX {
        app.limits.check(ip, &format!("private-{n}"));
    }
    assert_eq!(login("private-limited").await.unwrap().status(), 429);
    for n in 0..=IP_MAX {
        let path = format!("/rest/ping?c=private-app&v=1.16.1&apiKey=private-{n}");
        let expected = if n == IP_MAX { 429 } else { 200 };
        assert_eq!(app.get(&path).await.status(), expected);
    }
    let text = metrics().render(&app.db);
    assert!(!text.contains("private-") && !text.contains("127.0.0.1"));
    for expected in [
        r#"melodico_auth_attempts_total{channel="web",result="ok"} 1"#,
        r#"melodico_auth_attempts_total{channel="web",result="denied"} 1"#,
        r#"melodico_auth_attempts_total{channel="web",result="limited"} 1"#,
        r#"melodico_auth_attempts_total{channel="session",result="ok"} 1"#,
        r#"melodico_auth_attempts_total{channel="oidc",result="error"} 1"#,
        r#"melodico_auth_attempts_total{channel="app",result="limited"} 1"#,
        r#"melodico_rate_limit_rejections_total{scope="login"} 1"#,
        r#"melodico_rate_limit_rejections_total{scope="app"} 1"#,
    ] {
        assert!(
            text.lines().any(|line| line == expected),
            "missing {expected} in {text}"
        );
    }
    assert!(text.contains(r#"melodico_auth_attempts_total{channel="session",result="denied"}"#));
}

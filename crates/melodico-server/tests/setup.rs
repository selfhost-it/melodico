//! The first admin with the setup code: `GET /api/setup/status` and `POST /api/setup`.

mod common;

use std::time::{Duration, Instant};

use common::TestApp;
use melodico_core::config::InitialAdmin;
use melodico_core::users::{self, NewUser};
use melodico_server::Site;
use melodico_server::setup::{Setup, first_start};
use serde_json::{Value, json};

const CODE: &str = "ABCD-EFGH";
const PASSWORD: &str = "correct horse battery";

async fn waiting() -> TestApp {
    TestApp::start_full(Site::default(), Setup::with_code(CODE)).await
}

async fn setup(app: &TestApp, code: &str, username: &str, password: &str) -> reqwest::Response {
    app.client
        .post(app.url("/api/setup"))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "code": code, "username": username, "password": password }))
        .send()
        .await
        .unwrap()
}

/// True while the setup waits: 200 `{"needs_setup": true}`; false once it is done: 409 `setup_done`.
async fn needs_setup(app: &TestApp) -> bool {
    let response = app.get("/api/setup/status").await;
    if response.status() == 409 {
        assert_eq!(code_of(response).await.1, "setup_done");
        return false;
    }
    let status: Value = response.json().await.unwrap();
    assert_eq!(status, json!({ "needs_setup": true }));
    true
}

async fn code_of(response: reqwest::Response) -> (u16, String) {
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap();
    (
        status,
        body["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    )
}

#[tokio::test]
async fn the_right_code_creates_the_admin_and_signs_in_once() {
    let app = waiting().await;
    assert!(needs_setup(&app).await);
    let created = setup(&app, "abcd efgh", " giulia ", PASSWORD).await;
    assert_eq!(created.status(), 200);
    assert!(
        created.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .starts_with("melodico_session=")
    );
    let profile: Value = created.json().await.unwrap();
    assert_eq!(
        (profile["username"].as_str(), profile["role"].as_str()),
        (Some("giulia"), Some("admin"))
    );
    let me: Value = app.get("/api/auth/me").await.json().await.unwrap();
    assert_eq!(me["role"], "admin");
    assert!(!needs_setup(&app).await);
    let again = setup(&app, CODE, "marco", PASSWORD).await;
    assert_eq!(code_of(again).await, (409, "setup_done".to_owned()));
    let login = app
        .client
        .post(app.url("/api/auth/login"))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "username": "giulia", "password": PASSWORD }))
        .send()
        .await
        .unwrap();
    assert_eq!(login.status(), 200);
    app.stop().await;
}

#[tokio::test]
async fn a_wrong_code_or_a_weak_password_creates_nobody() {
    let app = waiting().await;
    let wrong = setup(&app, "ABCD-EFGJ", "giulia", PASSWORD).await;
    assert_eq!(code_of(wrong).await, (401, "invalid_setup_code".to_owned()));
    let weak = setup(&app, CODE, "giulia", "short").await;
    assert_eq!(code_of(weak).await, (422, "weak_password".to_owned()));
    let empty = setup(&app, CODE, "  ", PASSWORD).await;
    assert_eq!(code_of(empty).await, (422, "invalid_username".to_owned()));
    assert!(!users::admin_exists(&app.db).await.unwrap());
    assert!(needs_setup(&app).await);
    assert_eq!(setup(&app, CODE, "giulia", PASSWORD).await.status(), 200);
    app.stop().await;
}

#[tokio::test]
async fn without_a_code_the_setup_is_done() {
    let app = TestApp::start().await;
    let status = app.get("/api/setup/status").await;
    assert_eq!(code_of(status).await, (409, "setup_done".to_owned()));
    let refused = setup(&app, CODE, "giulia", PASSWORD).await;
    assert_eq!(code_of(refused).await, (409, "setup_done".to_owned()));
    app.stop().await;
}

#[tokio::test]
async fn wrong_codes_slow_down_and_then_get_429() {
    let app = waiting().await;
    let start = Instant::now();
    let attempts: Vec<_> = (0..25)
        .map(|_| {
            let (client, url) = (app.client.clone(), app.url("/api/setup"));
            tokio::spawn(async move {
                let body =
                    json!({ "code": "ABCD-EFGJ", "username": "giulia", "password": PASSWORD });
                let request = client.post(url).header("sec-fetch-site", "same-origin");
                request.json(&body).send().await.unwrap().status().as_u16()
            })
        })
        .collect();
    let mut statuses = Vec::new();
    for attempt in attempts {
        statuses.push(attempt.await.unwrap());
    }
    // 5 at once, then those that start within 16 s, after 1, 3, 7 and 15 s; the others get 429.
    assert_eq!(
        statuses.iter().filter(|&&s| s == 401).count(),
        9,
        "{statuses:?}"
    );
    assert_eq!(
        statuses.iter().filter(|&&s| s == 429).count(),
        16,
        "{statuses:?}"
    );
    // After 5 failures the attempts on the code wait, 16 s at most.
    let elapsed = start.elapsed();
    assert!(
        (Duration::from_secs(8)..Duration::from_secs(25)).contains(&elapsed),
        "{elapsed:?}"
    );
    app.stop().await;
}

#[tokio::test]
async fn a_start_without_an_admin_needs_the_setup() {
    let app = TestApp::start().await;
    assert!(first_start(&app.db, None).await.unwrap().needed());
    let user = NewUser {
        username: "giulia",
        display_name: "giulia",
        role: "user",
        password_hash: None,
    };
    users::create(&app.db, user).await.unwrap();
    assert!(first_start(&app.db, None).await.unwrap().needed());
    users::create(
        &app.db,
        NewUser {
            username: "marco",
            role: "admin",
            ..user
        },
    )
    .await
    .unwrap();
    assert!(!first_start(&app.db, None).await.unwrap().needed());
    app.stop().await;
}

#[tokio::test]
async fn with_a_preset_admin_the_setup_does_not_show() {
    let app = TestApp::start().await;
    let password_file = app.data_dir().join("admin-password");
    std::fs::write(&password_file, PASSWORD).unwrap();
    let preset = InitialAdmin {
        username: "admin".to_owned(),
        password: None,
        password_file: Some(password_file),
    };
    assert!(!first_start(&app.db, Some(&preset)).await.unwrap().needed());
    assert!(users::admin_exists(&app.db).await.unwrap());
    app.stop().await;
}

#[tokio::test]
async fn a_preset_user_who_is_not_an_admin_leaves_the_setup_code() {
    let app = TestApp::start().await;
    let user = NewUser {
        username: "giulia",
        display_name: "giulia",
        role: "user",
        password_hash: None,
    };
    users::create(&app.db, user).await.unwrap();
    let password_file = app.data_dir().join("admin-password");
    std::fs::write(&password_file, PASSWORD).unwrap();
    let preset = InitialAdmin {
        username: "giulia".to_owned(),
        password: None,
        password_file: Some(password_file),
    };
    assert!(first_start(&app.db, Some(&preset)).await.unwrap().needed());
    app.stop().await;
}

#[tokio::test]
async fn a_start_with_only_disabled_admins_needs_the_setup() {
    let app = TestApp::start().await;
    let admin = NewUser {
        username: "marco",
        display_name: "marco",
        role: "admin",
        password_hash: None,
    };
    let id = users::create(&app.db, admin).await.unwrap();
    assert!(!first_start(&app.db, None).await.unwrap().needed());
    sqlx::query("UPDATE users SET disabled = 1 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert!(first_start(&app.db, None).await.unwrap().needed());
    app.stop().await;
}

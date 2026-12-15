//! Limits on failed sign-ins over HTTP; their thresholds and windows are tested in
//! `src/limits/tests.rs`.

mod common;

use std::time::{Duration, Instant};

use common::TestApp;
use serde_json::{Value, json};

async fn login(app: &TestApp, username: &str) -> reqwest::Response {
    app.client
        .post(app.url("/api/auth/login"))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "username": username, "password": "wrong password" }))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn a_username_slows_down_after_5_failures() {
    let app = TestApp::start().await;
    for _ in 0..5 {
        assert_eq!(login(&app, "giulia").await.status(), 401);
    }
    let start = Instant::now();
    assert_eq!(login(&app, "giulia").await.status(), 401);
    assert!(
        start.elapsed() >= Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
    app.stop().await;
}

#[tokio::test]
async fn sign_ins_in_parallel_from_an_address_stop_at_20() {
    let app = TestApp::start().await;
    let requests: Vec<_> = (0..25)
        .map(|n| {
            let (client, url) = (app.client.clone(), app.url("/api/auth/login"));
            tokio::spawn(async move {
                let body = json!({ "username": format!("user{n}"), "password": "wrong password" });
                let request = client.post(url).header("sec-fetch-site", "same-origin");
                request.json(&body).send().await.unwrap().status().as_u16()
            })
        })
        .collect();
    let mut statuses = Vec::new();
    for request in requests {
        statuses.push(request.await.unwrap());
    }
    assert_eq!(
        statuses.iter().filter(|&&s| s == 401).count(),
        20,
        "{statuses:?}"
    );
    assert_eq!(
        statuses.iter().filter(|&&s| s == 429).count(),
        5,
        "{statuses:?}"
    );
    app.stop().await;
}

#[tokio::test]
async fn an_address_with_20_failures_gets_429_with_retry_after() {
    let app = TestApp::start().await;
    for n in 0..20 {
        assert_eq!(login(&app, &format!("user{n}")).await.status(), 401);
    }
    let refused = login(&app, "giulia").await;
    assert_eq!(refused.status(), 429);
    let retry: u64 = refused.headers()["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((890..=900).contains(&retry), "{retry}");
    let body: Value = refused.json().await.unwrap();
    assert_eq!(body["error"]["code"], "too_many_attempts");
    app.stop().await;
}

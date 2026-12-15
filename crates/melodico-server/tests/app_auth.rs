//! The sign-in of the Subsonic apps with their keys, and its limits.

mod common;

use std::net::IpAddr;
use std::time::{Duration, Instant};

use common::TestApp;
use melodico_server::app_auth::{AuthError, Credentials, authenticate};
use melodico_server::limits::{IP_MAX, Verdict};
use serde_json::{Value, json};
use tokio::task::JoinSet;

const HOME: &str = "192.0.2.7";

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

/// A new key of the user of `client`: its id and the key.
async fn new_key(app: &TestApp, client: &reqwest::Client) -> (i64, String) {
    let created: Value = client
        .post(app.url("/api/me/app-keys"))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "name": "Telefono" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let key = created["key"].as_str().unwrap().to_owned();
    (created["id"].as_i64().unwrap(), key)
}

#[tokio::test]
async fn an_app_signs_in_until_its_key_is_revoked() {
    let app = TestApp::start().await;
    let (id, client) = app.user("giulia", "user").await;
    let (key_id, key) = new_key(&app, &client).await;
    let user = authenticate(
        &app.state,
        Credentials::ApiKey(&key),
        ip(HOME),
        Some("Feishin"),
    )
    .await
    .unwrap();
    assert_eq!(user.user_id, id);
    let password = Credentials::Password {
        username: "giulia",
        password: &key,
    };
    assert_eq!(
        authenticate(&app.state, password, ip(HOME), None)
            .await
            .map(|u| u.user_id),
        Ok(id)
    );

    let keys: Vec<Value> = client
        .get(app.url("/api/me/app-keys"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(keys[0]["client"], "Feishin", "the use is recorded");
    assert_eq!(keys[0]["last_ip"], HOME);

    let revoked = client
        .delete(app.url(&format!("/api/me/app-keys/{key_id}")))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(revoked.status(), 204);
    for credentials in [Credentials::ApiKey(&key), password] {
        assert_eq!(
            authenticate(&app.state, credentials, ip(HOME), None).await,
            Err(AuthError::Wrong),
            "refused at once"
        );
    }
    app.stop().await;
}

#[tokio::test]
async fn only_wrong_credentials_reach_the_limits_of_the_apps() {
    let app = TestApp::start().await;
    let (_, client) = app.user("giulia", "user").await;
    let (_, key) = new_key(&app, &client).await;
    for _ in 0..IP_MAX {
        let wrong = authenticate(&app.state, Credentials::ApiKey("wrong"), ip(HOME), None).await;
        assert_eq!(wrong, Err(AuthError::Wrong));
    }
    let refused = authenticate(&app.state, Credentials::ApiKey("wrong"), ip(HOME), None).await;
    assert!(
        matches!(refused, Err(AuthError::TooManyAttempts(_))),
        "{refused:?}"
    );
    let right = authenticate(&app.state, Credentials::ApiKey(&key), ip(HOME), None).await;
    assert!(
        right.is_ok(),
        "a revoked key at the address locks no other app out: {right:?}"
    );
    assert_eq!(
        app.limits.check(ip(HOME), "giulia"),
        Verdict::Wait(Duration::ZERO),
        "the web sign-in keeps its own limits"
    );
    app.stop().await;
}

#[tokio::test]
async fn requests_in_parallel_with_the_right_key_pass_at_once() {
    let app = TestApp::start().await;
    let (_, client) = app.user("giulia", "user").await;
    let (_, key) = new_key(&app, &client).await;
    let started = Instant::now();
    let mut requests = JoinSet::new();
    for n in 0..2 * IP_MAX {
        let (state, key) = (app.state.clone(), key.clone());
        requests.spawn(async move {
            let credentials = if n % 2 == 0 {
                Credentials::ApiKey(&key)
            } else {
                Credentials::Password {
                    username: "giulia",
                    password: &key,
                }
            };
            authenticate(&state, credentials, ip(HOME), Some("Symfonium"))
                .await
                .map(|user| user.user_id)
        });
    }
    while let Some(signed_in) = requests.join_next().await {
        assert!(signed_in.unwrap().is_ok(), "no request refused");
    }
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "no request slowed down: {:?}",
        started.elapsed()
    );
    app.stop().await;
}

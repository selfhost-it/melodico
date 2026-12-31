//! A call to an AI function: the permission, the provider of the function, the daily
//! limits of the user and of the server, against a fake OpenAI-compatible server.

mod common;

use std::time::Duration;

use common::TestApp;
use melodico_core::access::{Access, Libraries, Permission, Quality, Role};
use melodico_core::ai::usage::{self, Limits};
use melodico_core::ai::{self, Function, Provider};
use melodico_core::settings;
use melodico_providers::ai::{Auth, TextRequest};
use melodico_server::ai::call::{Model, call};
use melodico_server::ai::{Ai, Endpoint};
use melodico_server::auth::CurrentUser;
use serde_json::json;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "sk-good-0042";
const DAY: &str = "2026-12-10";

/// A fake provider that answers `{"ok": true}` to `KEY` and 401 to any other key.
async fn provider() -> MockServer {
    let server = MockServer::start().await;
    let answer = json!({ "choices": [{ "message": { "content": "{\"ok\":true}" } }] });
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({ "error": {} })))
        .mount(&server)
        .await;
    server
}

/// The app with `OpenAI` at `server` with `key`, its costs accepted and `track_match` on it.
async fn app(server: &MockServer, key: &str) -> TestApp {
    let endpoint = Endpoint {
        url: Some(server.uri()),
        auth: Auth::Bearer(key.to_owned()),
    };
    let app = TestApp::start_ai(Ai::new([(Provider::OpenAi, endpoint)])).await;
    let (admin, _) = app.user("admin", "admin").await;
    ai::accept(&app.db, Provider::OpenAi, admin, 1)
        .await
        .unwrap();
    ai::assign(&app.db, Function::TrackMatch, Provider::OpenAi, "gpt-a")
        .await
        .unwrap();
    app
}

async fn set_limits(app: &TestApp, limits: Limits) {
    let value = serde_json::to_string(&limits).unwrap();
    settings::save(&app.db, &[(usage::LIMITS_KEY, value)])
        .await
        .unwrap();
}

/// A user of `app`, with the permission to use the AI if `use_ai`.
async fn user(app: &TestApp, name: &str, use_ai: bool) -> CurrentUser {
    let (user_id, _) = app.user(name, "user").await;
    let permissions = Role::User.defaults().with(Permission::UseAi, use_ai);
    let access = Access {
        role: Role::User,
        permissions,
        libraries: Libraries::ALL,
        max_quality: Quality::Original,
    };
    CurrentUser { user_id, access }
}

/// Calls `track_match` for `user`: `Ok` or the error code.
async fn match_tracks(app: &TestApp, user: &CurrentUser) -> Result<String, &'static str> {
    let request = TextRequest {
        system: "Match the tracks.".to_owned(),
        user: "Title".to_owned(),
        schema_name: "matches".to_owned(),
        schema: json!({ "type": "object" }),
        max_tokens: 100,
        timeout: Duration::from_secs(5),
    };
    let request = &request;
    let ask = |model| async move {
        match model {
            Model::Text(model) => model.complete(request).await,
            Model::Image(_) => unreachable!("a text function"),
        }
    };
    call(&app.state, user, Function::TrackMatch, DAY, ask)
        .await
        .map(|(value, _)| value)
        .map_err(|e| {
            if e.code == "provider_error" {
                assert_eq!(e.status, 502);
                assert_eq!(e.details, Some(json!({"reason":"invalid_key"})));
            }
            e.code
        })
}

#[tokio::test]
async fn a_user_needs_the_permission_and_a_function_with_a_usable_provider() {
    let server = provider().await;
    let app = app(&server, KEY).await;
    let without = user(&app, "bruno", false).await;
    assert_eq!(match_tracks(&app, &without).await, Err("forbidden"));
    let anna = user(&app, "anna", true).await;
    assert_eq!(match_tracks(&app, &anna).await.unwrap(), r#"{"ok":true}"#);
    ai::revoke(&app.db, Provider::OpenAi).await.unwrap();
    assert_eq!(match_tracks(&app, &anna).await, Err("ai_unavailable"));
    ai::unassign(&app.db, Function::TrackMatch).await.unwrap();
    assert_eq!(match_tracks(&app, &anna).await, Err("ai_unavailable"));
    let text = melodico_core::metrics::metrics().render(&app.db);
    assert!(text.contains(r#"ai_rejections_total{feature="text",reason="configuration"} 2"#));
    assert!(text.contains(r#"ai_rejections_total{feature="text",reason="other"} 1"#));
    // Refused before any call: only the first one counts.
    assert_eq!(
        usage::used(&app.db, anna.user_id, Function::TrackMatch, DAY)
            .await
            .unwrap(),
        1
    );
    app.stop().await;
}

#[tokio::test]
async fn the_daily_limits_of_the_user_and_of_the_server_stop_the_calls() {
    let server = provider().await;
    let app = app(&server, KEY).await;
    set_limits(
        &app,
        Limits {
            user_text: 2,
            server_text: 3,
            ..Limits::default()
        },
    )
    .await;
    let anna = user(&app, "anna", true).await;
    let bruno = user(&app, "bruno", true).await;
    for _ in 0..2 {
        assert!(match_tracks(&app, &anna).await.is_ok());
    }
    assert_eq!(match_tracks(&app, &anna).await, Err("ai_user_limit"));
    assert!(match_tracks(&app, &bruno).await.is_ok());
    assert_eq!(match_tracks(&app, &bruno).await, Err("ai_server_limit"));
    assert_eq!(server.received_requests().await.unwrap().len(), 3);
    let text = melodico_core::metrics::metrics().render(&app.db);
    assert!(text.contains(r#"ai_rejections_total{feature="text",reason="quota"} 2"#));
    app.stop().await;
}

#[tokio::test]
async fn a_provider_failure_is_a_502_and_the_call_does_not_count() {
    let server = provider().await;
    let app = app(&server, "sk-wrong").await;
    let anna = user(&app, "anna", true).await;
    assert_eq!(match_tracks(&app, &anna).await, Err("provider_error"));
    assert_eq!(
        usage::used(&app.db, anna.user_id, Function::TrackMatch, DAY)
            .await
            .unwrap(),
        0
    );
    app.stop().await;
}

#[tokio::test]
async fn the_admin_sets_the_limits_in_the_settings() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    let url = app.url("/api/admin/settings");
    let get = admin.get(&url).send().await.unwrap();
    let settings: serde_json::Value = get.json().await.unwrap();
    let defaults =
        json!({ "user_text": 50, "user_images": 10, "server_text": 500, "server_images": 100 });
    assert_eq!(settings["ai"], defaults);
    let limits = json!({ "user_text": 5, "user_images": 0, "server_text": 50, "server_images": 0 });
    let put = admin.put(&url).header("sec-fetch-site", "same-origin");
    let response = put.json(&json!({ "ai": limits })).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let saved: serde_json::Value = response.json().await.unwrap();
    assert_eq!(saved["ai"], limits);
    assert_eq!(usage::limits(&app.db).await.user_text, 5);
    let put = admin.put(&url).header("sec-fetch-site", "same-origin");
    let too_many = json!({ "ai": { "user_text": 100_001, "user_images": 0, "server_text": 0, "server_images": 0 } });
    assert_eq!(put.json(&too_many).send().await.unwrap().status(), 422);
    app.stop().await;
}

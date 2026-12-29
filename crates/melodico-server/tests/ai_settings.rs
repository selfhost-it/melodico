//! The AI providers in Settings: their connections, the costs accepted, the models and the
//! provider of each function, against a fake OpenAI-compatible server. The key never shows.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::TestApp;
use melodico_core::ai::Provider;
use melodico_providers::ai::Auth;
use melodico_server::ai::{Ai, Endpoint};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "sk-good-0042";
const WRONG: &str = "sk-wrong-0042";

/// A fake provider: its models for `KEY`, a 401 for any other key.
async fn provider() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/models"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "id": "gpt-b" }, { "id": "gpt-a" }]
        })))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": { "message": "Incorrect API key", "code": "invalid_api_key" }
        })))
        .mount(&server)
        .await;
    server
}

/// The app with `providers` at the fake server, each with `key`.
async fn app(server: &MockServer, key: &str, providers: &[Provider]) -> TestApp {
    let endpoint = || Endpoint {
        url: Some(server.uri()),
        auth: Auth::Bearer(key.to_owned()),
    };
    TestApp::start_ai(Ai::new(providers.iter().map(|&p| (p, endpoint())))).await
}

/// `method path` with `body` as an admin of `app`: the status and the body, checked for the keys.
async fn admin(app: &TestApp, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    static ADMINS: AtomicUsize = AtomicUsize::new(0);
    let name = format!("admin-{}", ADMINS.fetch_add(1, Ordering::Relaxed));
    let (_, client) = app.user(&name, "admin").await;
    send(app, &client, method, path, body).await
}

async fn send(
    app: &TestApp,
    client: &reqwest::Client,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let response = common::http::send(app, client, method.parse().unwrap(), path, body).await;
    let status = response.status().as_u16();
    let text = response.text().await.unwrap();
    assert!(!text.contains(KEY) && !text.contains(WRONG), "{text}");
    (status, serde_json::from_str(&text).unwrap())
}

fn row<'a>(connections: &'a Value, name: &str) -> &'a Value {
    let rows = connections.as_array().unwrap();
    rows.iter().find(|c| c["name"] == name).unwrap()
}

#[tokio::test]
async fn without_keys_every_provider_is_not_configured_with_its_variables() {
    let app = TestApp::start().await;
    let (status, all) = admin(&app, "GET", "/api/admin/connections", None).await;
    assert_eq!(status, 200);
    assert_eq!(all.as_array().unwrap().len(), 7, "{all}");
    for provider in Provider::ALL {
        let row = row(&all, provider.as_str());
        assert_eq!(row["state"], "not_configured", "{row}");
        assert_eq!(row["message"], Value::Null);
    }
    assert_eq!(
        row(&all, "openai")["variables"],
        json!(["MELODICO_AI__OPENAI__API_KEY"])
    );
    let ollama = row(&all, "ollama");
    assert_eq!(ollama["variables"], json!(["MELODICO_AI__OLLAMA__URL"]));
    assert_eq!(
        ollama["optional_variables"],
        json!([
            "MELODICO_AI__OLLAMA__TOKEN",
            "MELODICO_AI__OLLAMA__USERNAME",
            "MELODICO_AI__OLLAMA__PASSWORD"
        ])
    );
    app.stop().await;
}

#[tokio::test]
async fn a_key_the_provider_takes_is_ok_and_a_refused_one_is_an_error_with_the_message() {
    let server = provider().await;
    let good = app(&server, KEY, &[Provider::OpenAi]).await;
    let (_, all) = admin(&good, "GET", "/api/admin/connections", None).await;
    assert_eq!(row(&all, "openai")["state"], "ok", "{all}");
    assert_eq!(row(&all, "anthropic")["state"], "not_configured");
    good.stop().await;
    let wrong = app(&server, WRONG, &[Provider::Xai]).await;
    let (_, all) = admin(&wrong, "GET", "/api/admin/connections", None).await;
    let xai = row(&all, "xai");
    assert_eq!(xai["state"], "error", "{all}");
    assert_eq!(
        xai["message"],
        "the API key is not valid or may not use this model"
    );
    wrong.stop().await;
}

#[tokio::test]
async fn the_models_come_from_the_provider() {
    let server = provider().await;
    let app = app(&server, KEY, &[Provider::OpenAi]).await;
    let (status, models) = admin(&app, "GET", "/api/admin/ai/models/openai", None).await;
    assert_eq!((status, models), (200, json!(["gpt-a", "gpt-b"])));
    let (status, body) = admin(&app, "GET", "/api/admin/ai/models/google", None).await;
    assert_eq!(status, 422, "{body}");
    // Anthropic makes no images.
    let (status, _) = admin(
        &app,
        "GET",
        "/api/admin/ai/models/anthropic?image=true",
        None,
    )
    .await;
    assert_eq!(status, 422);
    app.stop().await;
    let wrong = self::app(&server, WRONG, &[Provider::OpenAi]).await;
    let (status, body) = admin(&wrong, "GET", "/api/admin/ai/models/openai", None).await;
    assert_eq!(status, 502, "{body}");
    assert_eq!(body["error"]["code"], "provider_error");
    wrong.stop().await;
}

#[tokio::test]
async fn costs_are_accepted_per_configured_provider_with_who_and_when() {
    let server = provider().await;
    let app = app(&server, KEY, &[Provider::OpenAi]).await;
    let (_, client) = app.user("anna", "admin").await;
    let info = |client: reqwest::Client| {
        let app = &app;
        async move { send(app, &client, "GET", "/api/server/info", None).await.1 }
    };
    assert_eq!(info(client.clone()).await["features"]["ai"], false);
    let accept = json!({ "accepted": true });
    let (status, _) = send(
        &app,
        &client,
        "PUT",
        "/api/admin/ai/costs/google",
        Some(accept.clone()),
    )
    .await;
    assert_eq!(status, 422, "not configured");
    let (status, settings) = send(
        &app,
        &client,
        "PUT",
        "/api/admin/ai/costs/openai",
        Some(accept),
    )
    .await;
    assert_eq!(status, 200, "{settings}");
    let openai = &settings["providers"][0];
    assert_eq!(openai["name"], "openai");
    assert_eq!(openai["configured"], true);
    assert_eq!(openai["images"], true);
    assert_eq!(openai["costs"]["by"], "anna");
    assert!(openai["costs"]["at"].as_i64().unwrap() > 0);
    assert_eq!(settings["providers"][1]["costs"], Value::Null);
    assert_eq!(info(client.clone()).await["features"]["ai"], true);
    let revoke = json!({ "accepted": false });
    let (_, settings) = send(
        &app,
        &client,
        "PUT",
        "/api/admin/ai/costs/openai",
        Some(revoke),
    )
    .await;
    assert_eq!(settings["providers"][0]["costs"], Value::Null);
    assert_eq!(info(client).await["features"]["ai"], false);
    app.stop().await;
}

#[tokio::test]
async fn a_function_takes_only_a_configured_provider_with_its_costs_accepted() {
    let server = provider().await;
    let app = app(&server, KEY, &[Provider::OpenAi, Provider::Anthropic]).await;
    let (_, client) = app.user("admin", "admin").await;
    let set = |provider: &str, model: &str| json!({ "provider": provider, "model": model });
    let put = |function: &str, body: Value| {
        let (app, client) = (&app, client.clone());
        let path = format!("/api/admin/ai/functions/{function}");
        async move { send(app, &client, "PUT", &path, Some(body)).await }
    };
    // Not configured.
    assert_eq!(put("track_match", set("google", "gemini")).await.0, 422);
    // Configured, costs not accepted.
    assert_eq!(put("track_match", set("openai", "gpt-a")).await.0, 422);
    for provider in ["openai", "anthropic"] {
        let path = format!("/api/admin/ai/costs/{provider}");
        let body = Some(json!({ "accepted": true }));
        assert_eq!(send(&app, &client, "PUT", &path, body).await.0, 200);
    }
    // Anthropic makes no images; a model is needed.
    assert_eq!(put("cover_image", set("anthropic", "claude")).await.0, 422);
    assert_eq!(put("track_match", set("openai", " ")).await.0, 422);
    let (status, settings) = put("track_match", set("openai", "gpt-a")).await;
    assert_eq!(status, 200, "{settings}");
    assert_eq!(
        settings["functions"][0],
        json!({ "name": "track_match", "image": false, "provider": "openai", "model": "gpt-a" })
    );
    // "Genera copertina" shows only once `cover_image` has a usable provider.
    let (on, by) = (&app, &client);
    let info = move || async move { send(on, by, "GET", "/api/server/info", None).await.1 };
    assert_eq!(info().await["features"]["ai"], true);
    assert_eq!(info().await["features"]["ai_cover"], false);
    assert_eq!(
        put("cover_image", set("openai", "gpt-image-1")).await.0,
        200
    );
    assert_eq!(info().await["features"]["ai_cover"], true);
    let path = "/api/admin/ai/functions/track_match";
    let (status, settings) = send(&app, &client, "DELETE", path, None).await;
    assert_eq!(status, 200);
    assert_eq!(settings["functions"][0]["provider"], Value::Null);
    assert_eq!(settings["functions"][3]["provider"], "openai");
    let costs = Some(json!({ "accepted": false }));
    let path = "/api/admin/ai/costs/openai";
    assert_eq!(send(&app, &client, "PUT", path, costs).await.0, 200);
    assert_eq!(info().await["features"]["ai_cover"], false);
    app.stop().await;
}

#[tokio::test]
async fn only_an_admin_reads_and_changes_the_ai() {
    let app = TestApp::start().await;
    let (_, user) = app.user("giulia", "user").await;
    let (status, body) = send(&app, &user, "GET", "/api/admin/ai", None).await;
    assert_eq!(status, 403);
    assert_eq!(body["error"]["code"], "forbidden");
    let (status, settings) = admin(&app, "GET", "/api/admin/ai", None).await;
    assert_eq!(status, 200);
    assert_eq!(settings["providers"].as_array().unwrap().len(), 6);
    assert!(
        settings["providers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["configured"] == false)
    );
    assert_eq!(settings["functions"].as_array().unwrap().len(), 4);
    app.stop().await;
}

#[tokio::test]
async fn a_malformed_or_empty_google_catalog_keeps_both_cover_assignments() {
    let server = MockServer::start().await;
    let app = app(&server, KEY, &[Provider::Google]).await;
    let (_, client) = app.user("admin", "admin").await;
    let costs = "/api/admin/ai/costs/google";
    let accept = json!({"accepted":true});
    assert_eq!(send(&app, &client, "PUT", costs, Some(accept)).await.0, 200);
    for (function, model) in [
        ("cover_prompt", "models/gemini-2.5-flash"),
        ("cover_image", "gemini-2.5-flash-image"),
    ] {
        let url = format!("/api/admin/ai/functions/{function}");
        let choice = json!({"provider":"google", "model":model});
        assert_eq!(send(&app, &client, "PUT", &url, Some(choice)).await.0, 200);
    }
    let settings = "/api/admin/ai";
    let before = send(&app, &client, "GET", settings, None).await;
    assert_eq!(before.0, 200);
    for (data, expected) in [
        (json!([{"id":"gemini-2.5-pro"}, {}]), 502),
        (json!([]), 200),
    ] {
        let _listed = Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data":data})))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        let catalog = "/api/admin/ai/models/google";
        let (status, answer) = send(&app, &client, "GET", catalog, None).await;
        assert_eq!(status, expected);
        if expected == 502 {
            assert_eq!(answer["error"]["code"], "provider_error");
        } else {
            assert_eq!(answer, json!([]));
        }
        assert_eq!(send(&app, &client, "GET", settings, None).await, before);
    }
    app.stop().await;
}

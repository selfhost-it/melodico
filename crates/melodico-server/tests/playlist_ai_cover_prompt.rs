//! The prompt of a generated playlist cover over HTTP: the draft from the playlist, or the
//! prompt that the text model of `cover_prompt` writes, against a fake OpenAI-compatible server.

mod common;

use common::TestApp;
use melodico_core::ai::{self, Function, Provider, usage};
use melodico_providers::ai::Auth;
use melodico_server::ai::{Ai, Endpoint};
use reqwest::Client;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const REFINED: &str = "A fox under the northern lights, deep blue and gold";

/// A fake provider whose text model always answers `REFINED`.
async fn provider() -> MockServer {
    let server = MockServer::start().await;
    let content = json!({ "prompt": REFINED }).to_string();
    let answer = json!({ "choices": [{ "message": { "content": content } }] });
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer))
        .mount(&server)
        .await;
    server
}

/// The app with `OpenAI` at `server`, its costs accepted, and its admin.
async fn app(server: &MockServer) -> (TestApp, i64, Client) {
    let endpoint = Endpoint {
        url: Some(server.uri()),
        auth: Auth::Bearer("sk-test".to_owned()),
    };
    let app = TestApp::start_ai(Ai::new([(Provider::OpenAi, endpoint)])).await;
    let (admin_id, admin) = app.user("admin", "admin").await;
    ai::accept(&app.db, Provider::OpenAi, admin_id, 1)
        .await
        .unwrap();
    (app, admin_id, admin)
}

/// POSTs `body` to `path` from `client`: the status and the body.
async fn post(app: &TestApp, client: &Client, path: &str, body: Value) -> (u16, Value) {
    let response = client
        .post(app.url(path))
        .header("sec-fetch-site", "same-origin")
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

/// A new playlist of `client`: its id.
async fn playlist(app: &TestApp, client: &Client) -> i64 {
    let body = json!({ "name": "Sera", "description": "Per le sere d'inverno" });
    let (status, made) = post(app, client, "/api/playlists", body).await;
    assert_eq!(status, 201);
    made["id"].as_i64().unwrap()
}

#[tokio::test]
async fn without_a_text_model_the_prompt_is_the_draft_of_the_playlist() {
    let server = provider().await;
    let (app, _, admin) = app(&server).await;
    let id = playlist(&app, &admin).await;
    let (status, answer) = post(
        &app,
        &admin,
        &format!("/api/playlists/{id}/cover/prompt"),
        json!({}),
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["refined"], false);
    let prompt = answer["prompt"].as_str().unwrap();
    assert!(prompt.contains("\"Sera\""), "{prompt}");
    assert!(prompt.contains("Per le sere d'inverno"), "{prompt}");
    assert_eq!(server.received_requests().await.unwrap().len(), 0);

    let path = format!("/api/playlists/{id}/cover/prompt");
    let (status, italian) = post(&app, &admin, &format!("{path}?lang=it"), json!({})).await;
    assert_eq!(status, 200);
    assert!(
        italian["prompt"]
            .as_str()
            .unwrap()
            .starts_with("Copertina per")
    );
    assert_eq!(
        post(&app, &admin, &format!("{path}?lang=fr"), json!({}))
            .await
            .0,
        422
    );
    // A user without the permission "use the AI" gets no prompt, even for a playlist of their own;
    // another's playlist is not found.
    let (_, bruno) = app.user("bruno", "user").await;
    let own = playlist(&app, &bruno).await;
    let (status, answer) = post(
        &app,
        &bruno,
        &format!("/api/playlists/{own}/cover/prompt"),
        json!({}),
    )
    .await;
    assert_eq!(
        (status, answer["error"]["code"].as_str()),
        (403, Some("forbidden"))
    );
    let (status, _) = post(
        &app,
        &bruno,
        &format!("/api/playlists/{id}/cover/prompt"),
        json!({}),
    )
    .await;
    assert_eq!(status, 404);
    app.stop().await;
}

#[tokio::test]
async fn the_text_model_of_cover_prompt_writes_the_prompt_again() {
    let server = provider().await;
    let (app, admin_id, admin) = app(&server).await;
    ai::assign(&app.db, Function::CoverPrompt, Provider::OpenAi, "gpt-a")
        .await
        .unwrap();
    let id = playlist(&app, &admin).await;
    let (status, answer) = post(
        &app,
        &admin,
        &format!("/api/playlists/{id}/cover/prompt?lang=it"),
        json!({}),
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer, json!({ "prompt": REFINED, "refined": true }));
    // The model got the draft, and the call counts.
    let sent = server.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(&sent[0].body).unwrap();
    assert!(body.to_string().contains("Per le sere d'inverno"), "{body}");
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("in Italian")
    );
    app.ai_calls_past_midnight().await;
    let used = usage::used(&app.db, admin_id, Function::CoverPrompt, &usage::today()).await;
    assert_eq!(used.unwrap(), 1);
    app.stop().await;
}

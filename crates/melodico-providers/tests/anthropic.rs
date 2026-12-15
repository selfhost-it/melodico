//! Contract of the Anthropic Messages API against a fake server: request, parsing, errors.

mod common;

use std::time::Duration;

use common::{FakeServer, json};
use melodico_providers::ai::{AiError, Anthropic, TextModel, TextRequest, complete_json};
use serde::Deserialize;
use serde_json::{Value, json as j};

#[derive(Debug, Deserialize, PartialEq)]
struct Playlist {
    tracks: Vec<u32>,
}

fn request() -> TextRequest {
    TextRequest {
        system: "Pick tracks for the description.".into(),
        user: "Rainy Sunday".into(),
        schema_name: "playlist".into(),
        schema: j!({"type": "object", "properties": {"tracks": {"type": "array", "items": {"type": "integer"}}},
            "required": ["tracks"], "additionalProperties": false}),
        max_tokens: 1000,
        timeout: Duration::from_secs(5),
    }
}

fn message(content: &Value, stop_reason: &str) -> Value {
    j!({"id": "msg_1", "type": "message", "role": "assistant", "model": "claude-x", "content": content,
        "stop_reason": stop_reason, "usage": {"input_tokens": 10, "output_tokens": 5}})
}

fn client(server: &FakeServer) -> Anthropic {
    Anthropic::new(&server.url, "sk-ant-test", "claude-x")
}

#[tokio::test]
async fn the_message_request_asks_for_json_output_with_the_schema() {
    // A thinking block comes before the text, and the text may come in more than one block.
    let content = j!([{"type": "thinking", "thinking": "", "signature": "s"},
        {"type": "text", "text": "{\"tracks\": "}, {"type": "text", "text": "[3, 1]}"}]);
    let server = FakeServer::start(vec![json(200, &message(&content, "end_turn"))]).await;
    let answer = complete_json::<Playlist>(&client(&server), &request()).await;
    assert_eq!(answer, Ok(Playlist { tracks: vec![3, 1] }));

    let sent = server.request();
    assert_eq!(
        (sent.method.as_str(), sent.uri.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(sent.header("x-api-key"), Some("sk-ant-test"));
    assert_eq!(sent.header("anthropic-version"), Some("2023-06-01"));
    assert_eq!(sent.header("authorization"), None);
    assert_eq!(
        sent.body,
        j!({
            "model": "claude-x",
            "max_tokens": 1000,
            "system": "Pick tracks for the description.",
            "messages": [{"role": "user", "content": "Rainy Sunday"}],
            "output_config": {"format": {"type": "json_schema", "schema": request().schema}},
        })
    );
}

#[tokio::test]
async fn a_refusal_is_refused() {
    let server = FakeServer::start(vec![json(200, &message(&j!([]), "refusal"))]).await;
    assert_eq!(
        client(&server).complete(&request()).await,
        Err(AiError::Refused)
    );
}

#[tokio::test]
async fn provider_errors_are_mapped() {
    let error =
        |kind: &str, text: &str| j!({"type": "error", "error": {"type": kind, "message": text}});
    let cases = [
        (
            json(401, &error("authentication_error", "invalid x-api-key")),
            AiError::InvalidKey,
        ),
        (
            json(403, &error("permission_error", "not allowed")),
            AiError::InvalidKey,
        ),
        (
            json(
                400,
                &error(
                    "invalid_request_error",
                    "Your credit balance is too low to access the Anthropic API.",
                ),
            ),
            AiError::Quota,
        ),
        (
            json(429, &error("rate_limit_error", "slow down")).header("retry-after", "7"),
            AiError::RateLimited {
                retry_after: Some(Duration::from_secs(7)),
            },
        ),
        (
            json(529, &error("overloaded_error", "Overloaded")),
            AiError::Unavailable,
        ),
        (
            json(404, &error("not_found_error", "model: claude-x")),
            AiError::Provider {
                status: 404,
                message: "model: claude-x".into(),
            },
        ),
    ];
    for (reply, expected) in cases {
        let server = FakeServer::start(vec![reply]).await;
        assert_eq!(client(&server).complete(&request()).await, Err(expected));
    }
}

#[tokio::test]
async fn a_slow_provider_times_out() {
    let reply = json(200, &message(&j!([]), "end_turn")).after(Duration::from_secs(3));
    let server = FakeServer::start(vec![reply]).await;
    let request = TextRequest {
        timeout: Duration::from_millis(200),
        ..request()
    };
    assert_eq!(
        client(&server).complete(&request).await,
        Err(AiError::Timeout)
    );
}

#[tokio::test]
async fn models_are_read_page_by_page() {
    let page = |ids: &[&str], more: bool| {
        let data: Vec<Value> = ids
            .iter()
            .map(|id| j!({"type": "model", "id": id, "display_name": id}))
            .collect();
        j!({"data": data, "has_more": more, "first_id": ids[0], "last_id": ids[ids.len() - 1]})
    };
    let replies = vec![
        json(200, &page(&["claude-b", "claude-c"], true)),
        json(200, &page(&["claude-a"], false)),
    ];
    let server = FakeServer::start(replies).await;
    let models = client(&server).models().await;
    assert_eq!(
        models,
        Ok(vec![
            "claude-a".to_owned(),
            "claude-b".to_owned(),
            "claude-c".to_owned()
        ])
    );
    let sent = server.requests();
    let uris: Vec<_> = sent.iter().map(|r| r.uri.as_str()).collect();
    assert_eq!(
        uris,
        [
            "/v1/models?limit=1000",
            "/v1/models?limit=1000&after_id=claude-c"
        ]
    );
    assert!(
        sent.iter()
            .all(|r| r.header("x-api-key") == Some("sk-ant-test"))
    );
}

#[test]
fn the_key_stays_out_of_debug() {
    let client = Anthropic::new(Anthropic::BASE_URL, "sk-ant-secret", "claude-x");
    assert!(!format!("{client:?}").contains("sk-ant-secret"));
}

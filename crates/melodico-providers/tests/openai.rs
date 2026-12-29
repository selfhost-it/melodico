//! Contract of the OpenAI-compatible text providers against a fake server: request, parsing, errors.

mod common;

use std::time::Duration;

use common::{FakeServer, json};
use melodico_providers::ai::{
    AiError, Auth, OpenAiCompatible, Preset, TextModel, TextRequest, complete_json,
};
use serde::Deserialize;
use serde_json::{Value, json as j};

#[derive(Debug, Deserialize, PartialEq)]
struct Match {
    track: u32,
}

fn request() -> TextRequest {
    TextRequest {
        system: "Match the track.".into(),
        user: "01 - Intro.flac, 3:12".into(),
        schema_name: "match".into(),
        schema: j!({"type": "object", "properties": {"track": {"type": "integer"}}, "required": ["track"], "additionalProperties": false}),
        max_tokens: 300,
        timeout: Duration::from_secs(5),
    }
}

fn chat(content: &str) -> Value {
    j!({"id": "c1", "object": "chat.completion", "choices": [{"index": 0, "finish_reason": "stop",
        "message": {"role": "assistant", "content": content, "refusal": null}}]})
}

fn client(server: &FakeServer, preset: Preset) -> OpenAiCompatible {
    OpenAiCompatible::new(
        preset,
        &format!("{}/", server.url),
        Auth::Bearer("sk-test".into()),
        "m-1",
    )
}

#[tokio::test]
async fn each_preset_sends_the_chat_request_it_documents() {
    for preset in [
        Preset::OpenAi,
        Preset::Xai,
        Preset::Moonshot,
        Preset::Gemini,
        Preset::Ollama,
    ] {
        let server = FakeServer::start(vec![json(200, &chat(r#"{"track": 7}"#))]).await;
        let answer = complete_json::<Match>(&client(&server, preset), &request()).await;
        assert_eq!(answer, Ok(Match { track: 7 }), "{preset:?}");

        let sent = server.request();
        let path = if preset == Preset::Ollama {
            "/v1/chat/completions"
        } else {
            "/chat/completions"
        };
        assert_eq!(
            (sent.method.as_str(), sent.uri.as_str()),
            ("POST", path),
            "{preset:?}"
        );
        assert_eq!(sent.header("authorization"), Some("Bearer sk-test"));
        let body = &sent.body;
        assert_eq!(body["model"], "m-1");
        assert_eq!(
            body["messages"][1],
            j!({"role": "user", "content": "01 - Intro.flac, 3:12"})
        );
        let (limit, other) = match preset {
            Preset::OpenAi | Preset::Xai => ("max_completion_tokens", "max_tokens"),
            _ => ("max_tokens", "max_completion_tokens"),
        };
        assert_eq!(
            (&body[limit], &body[other]),
            (&j!(300), &Value::Null),
            "{preset:?}"
        );
        let system = body["messages"][0]["content"].as_str().unwrap();
        if preset == Preset::Moonshot {
            assert_eq!(body["response_format"], j!({"type": "json_object"}));
            assert!(system.starts_with("Match the track.\n\nAnswer with one JSON object only"));
            assert!(system.ends_with(&request().schema.to_string()));
        } else {
            assert_eq!(system, "Match the track.");
            assert_eq!(
                body["response_format"],
                j!({"type": "json_schema", "json_schema": {"name": "match", "schema": request().schema, "strict": true}})
            );
        }
    }
}

#[tokio::test]
async fn invalid_json_is_asked_for_once_more() {
    let replies = vec![
        json(200, &chat(r#"{"track": "seven"}"#)),
        json(200, &chat(r#"{"track": 7}"#)),
    ];
    let server = FakeServer::start(replies).await;
    let answer = complete_json::<Match>(&client(&server, Preset::OpenAi), &request()).await;
    assert_eq!(answer, Ok(Match { track: 7 }));
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn refusals_and_filtered_answers_are_refused() {
    let refusal = j!({"choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": null, "refusal": "I can't help with that."}}]});
    let filtered = j!({"choices": [{"finish_reason": "content_filter", "message": {"role": "assistant", "content": ""}}]});
    for reply in [refusal, filtered] {
        let server = FakeServer::start(vec![json(200, &reply)]).await;
        let answer = client(&server, Preset::OpenAi).complete(&request()).await;
        assert_eq!(answer, Err(AiError::Refused));
    }
}

#[tokio::test]
async fn provider_errors_are_mapped() {
    let quota = j!({"error": {"message": "You exceeded your current quota", "type": "insufficient_quota", "code": "insufficient_quota"}});
    let rate = j!({"error": {"message": "Rate limit reached", "type": "requests", "code": "rate_limit_exceeded"}});
    let google = j!([{"error": {"code": 400, "message": "API key not valid.", "status": "INVALID_ARGUMENT"}}]);
    let cases = [
        (
            json(
                401,
                &j!({"error": {"code": "invalid_api_key", "message": "Incorrect API key"}}),
            ),
            AiError::InvalidKey,
        ),
        (json(429, &quota), AiError::Quota),
        (
            json(429, &rate).header("retry-after", "20"),
            AiError::RateLimited {
                retry_after: Some(Duration::from_secs(20)),
            },
        ),
        (json(400, &google), AiError::InvalidKey),
        (json(503, &j!({"error": "loading"})), AiError::Unavailable),
        (
            json(200, &j!({"choices": []})),
            AiError::Provider {
                status: 200,
                message: "the answer has no message content".into(),
            },
        ),
    ];
    for (reply, expected) in cases {
        let server = FakeServer::start(vec![reply]).await;
        assert_eq!(
            client(&server, Preset::Gemini).complete(&request()).await,
            Err(expected)
        );
    }
}

#[tokio::test]
async fn a_slow_provider_times_out() {
    let server =
        FakeServer::start(vec![json(200, &chat("{}")).after(Duration::from_secs(3))]).await;
    let request = TextRequest {
        timeout: Duration::from_millis(200),
        ..request()
    };
    assert_eq!(
        client(&server, Preset::Xai).complete(&request).await,
        Err(AiError::Timeout)
    );
}

#[tokio::test]
async fn models_are_read_from_the_provider() {
    let list = j!({"object": "list", "data": [{"id": "gpt-5-mini", "object": "model"}, {"id": "gpt-4.1", "object": "model"}]});
    let server = FakeServer::start(vec![json(200, &list)]).await;
    let models = client(&server, Preset::OpenAi).models().await;
    assert_eq!(
        models,
        Ok(vec!["gpt-4.1".to_owned(), "gpt-5-mini".to_owned()])
    );
    let sent = server.request();
    assert_eq!(
        (sent.method.as_str(), sent.uri.as_str()),
        ("GET", "/models")
    );
    assert_eq!(sent.header("authorization"), Some("Bearer sk-test"));
}

#[tokio::test]
async fn ollama_lists_its_tags_when_it_has_no_v1_models() {
    let tags = j!({"models": [{"name": "qwen3:8b", "model": "qwen3:8b"}, {"name": "llama3.2:latest", "model": "llama3.2:latest"}]});
    let server = FakeServer::start(vec![
        json(404, &j!({"error": "404 page not found"})),
        json(200, &tags),
    ])
    .await;
    let auth = Auth::Basic {
        user: "user".into(),
        password: "pass".into(),
    };
    let ollama = OpenAiCompatible::new(Preset::Ollama, &server.url, auth, "qwen3:8b");
    assert_eq!(
        ollama.models().await,
        Ok(vec!["llama3.2:latest".to_owned(), "qwen3:8b".to_owned()])
    );
    let sent = server.requests();
    let uris: Vec<_> = sent.iter().map(|r| r.uri.as_str()).collect();
    assert_eq!(uris, ["/v1/models", "/api/tags"]);
    assert!(
        sent.iter()
            .all(|r| r.header("authorization") == Some("Basic dXNlcjpwYXNz"))
    );
}

#[test]
fn presets_know_their_url_and_keys_stay_out_of_debug() {
    assert_eq!(Preset::OpenAi.base_url(), Some("https://api.openai.com/v1"));
    assert_eq!(Preset::Ollama.base_url(), None);
    let client = OpenAiCompatible::new(
        Preset::Xai,
        "https://api.x.ai/v1",
        Auth::Bearer("xai-secret".into()),
        "grok-4",
    );
    assert!(!format!("{client:?}").contains("xai-secret"));
}

#[tokio::test]
async fn gemini_lists_only_general_text_models_and_keeps_their_ids() {
    let list = j!({"data": [
        {"id": "models/antigravity-preview-05-2026"},
        {"id": "models/gemini-pro-latest"},
        {"id": "gemini-2.0-flash-001"},
        {"id": "models/gemini-2.5-flash"},
        {"id": "gemini-3.1-flash-lite-preview"},
        {"id": "models/gemini-2.5-pro-preview-06-05"},
        {"id": "gemini-3-flash-preview"},
        {"id": "models/gemini-flash-lite-latest"},
        {"id": "models/gemini-flash-latest"},
        {"id": "gemini-2.5-flash-lite"},
        {"id": "gemini-2.5-pro"},
        {"id": "models/gemini-2.5-flash-image"},
        {"id": "gemini-3-pro-image-preview"},
        {"id": "gemini-2.5-flash-preview-tts"},
        {"id": "models/gemini-embedding-001"},
        {"id": "gemini-2.5-flash-live"},
        {"id": "gemini-2.5-flash-native-audio-preview-12-2025"},
        {"id": "gemini-robotics-er-1.5-preview"},
        {"id": "gemini-3-pro-agent"},
        {"id": "models/gemini-3-flash-preview-unknown"},
        {"id": "models/unknown"}
    ]});
    let server = FakeServer::start(vec![json(200, &list)]).await;
    let gemini = OpenAiCompatible::new(
        Preset::Gemini,
        &format!("{}/openai", server.url),
        Auth::Bearer("sk-test".into()),
        "",
    );
    let models = gemini.models().await.unwrap();
    assert_eq!(
        models,
        [
            "gemini-2.0-flash-001",
            "gemini-2.5-flash-lite",
            "gemini-2.5-pro",
            "gemini-3-flash-preview",
            "gemini-3.1-flash-lite-preview",
            "models/gemini-2.5-flash",
            "models/gemini-2.5-pro-preview-06-05",
            "models/gemini-flash-latest",
            "models/gemini-flash-lite-latest",
            "models/gemini-pro-latest",
        ]
    );
    let sent = server.request();
    assert_eq!(
        (sent.method.as_str(), sent.uri.as_str()),
        ("GET", "/openai/models")
    );
}

#[tokio::test]
async fn an_unreadable_google_model_id_is_not_an_empty_or_partial_catalog() {
    let valid = j!({"id":"models/gemini-2.5-flash"});
    for bad in [
        j!({"name":"models/gemini-2.5-pro"}),
        j!({"id":null}),
        j!({"id":42}),
        j!({"id":" "}),
    ] {
        let list = j!({"data":[valid,bad]});
        let server = FakeServer::start(vec![json(200, &list)]).await;
        let result = client(&server, Preset::Gemini).models().await;
        assert!(matches!(result, Err(AiError::Provider { status: 200, .. })));
    }
    let empty = FakeServer::start(vec![json(200, &j!({"data":[]}))]).await;
    assert_eq!(client(&empty, Preset::Gemini).models().await, Ok(vec![]));
}

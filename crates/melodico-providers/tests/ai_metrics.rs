//! Exercise real clients against private generation endpoints.
use std::time::Duration;

use melodico_core::{db::testing::temp_db, metrics::metrics};
use melodico_providers::ai::{
    Anthropic, Auth, GeminiImages, ImageModel, ImageRequest, OpenAiCompatible, Preset, TextModel,
    TextRequest, complete_json,
};
use serde_json::{Value, json};
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::method};

async fn reply(server: &MockServer, value: Value) {
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(value))
        .up_to_n_times(1)
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn each_generation_reply_counts_once_even_if_retrying_without_full_usage() {
    let (_dir, db) = temp_db().await;
    let timeout = Duration::from_secs(5);
    let server = MockServer::start().await;
    let endpoint = server.uri();
    let request = TextRequest {
        user: "private-prompt".into(),
        system: "private-system".into(),
        schema_name: "thing".into(),
        schema: json!({}),
        max_tokens: 500,
        timeout,
    };
    reply(&server, json!({
        "choices":[{"message":{"content":"private-invalid"}}],
        "usage":{"prompt_tokens":12,"completion_tokens":3,"total_tokens":15,"extra":"private-text"}
    })).await;
    reply(
        &server,
        json!({
            "choices":[{"message":{"content":"true"}}],
            "usage":{"prompt_tokens":7,"completion_tokens":-1,"total_tokens":12}
        }),
    )
    .await;
    let model = OpenAiCompatible::new(Preset::OpenAi, &endpoint, Auth::None, "private-model");
    assert!(complete_json::<bool>(&model, &request).await.unwrap());

    let anthropic = Anthropic::new(&endpoint, "private-key", "private-model");
    reply(&server, json!({"content":[{"type":"text","text":"ok"}]})).await;
    anthropic.complete(&request).await.unwrap();
    reply(
        &server,
        json!({
            "content":[{"type":"text","text":"ok"}],
            "usage":{"input_tokens":0,"output_tokens":5}
        }),
    )
    .await;
    anthropic.complete(&request).await.unwrap();

    let image = ImageRequest {
        prompt: "private-image".into(),
        timeout,
    };
    let gemini = GeminiImages::new(&endpoint, "private-key", "private-model");
    reply(
        &server,
        json!({
            "promptFeedback":{"blockReason":"SAFETY"},
            "usageMetadata":{"promptTokenCount":4,"totalTokenCount":8}
        }),
    )
    .await;
    assert!(gemini.generate(&image).await.is_err());

    let text = metrics().render(&db);
    for line in [
        r#"provider_attempts_total{service="openai",result="invalid"} 1"#,
        r#"provider_retries_total{service="openai",reason="other"} 1"#,
        r#"provider_operations_total{service="openai",operation="text",result="ok"} 1"#,
        r#"ai_usage_reports_total{provider="openai",result="present"} 1"#,
        r#"ai_usage_reports_total{provider="openai",result="partial"} 1"#,
        r#"ai_tokens_total{provider="openai",direction="input"} 19"#,
        r#"ai_tokens_total{provider="openai",direction="output"} 3"#,
        r#"ai_usage_reports_total{provider="anthropic",result="missing"} 1"#,
        r#"ai_tokens_total{provider="anthropic",direction="input"} 0"#,
        r#"ai_tokens_total{provider="anthropic",direction="output"} 5"#,
        r#"ai_images_total{provider="google",result="error"} 1"#,
        r#"ai_tokens_total{provider="google",direction="input"} 4"#,
    ] {
        assert!(
            text.lines().any(|l| l == format!("melodico_{line}")),
            "missing {line} in {text}"
        );
    }
    assert_eq!(
        text.matches(r#"provider_operations_total{service="openai""#)
            .count(),
        1
    );
    assert!(!text.contains(r#"ai_tokens_total{provider="google",direction="output"}"#));
    assert!(!text.contains("private-") && !text.contains("127.0.0.1"));
}

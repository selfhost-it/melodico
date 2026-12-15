//! Contract of the image generators (the Images API of `OpenAI`, the Gemini API) against a fake server: request,
//! decoding and validation of the image, refusals.

mod common;

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use common::{FakeServer, json};
use melodico_providers::ai::{
    AiError, GeminiImages, ImageFormat, ImageModel, ImageRequest, OpenAiImages,
};
use serde_json::{Value, json as j};

/// A PNG of `size`×`size` pixels: signature, IHDR and IEND (the client checks no more).
fn png(size: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(size.to_be_bytes());
    bytes.extend(size.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0, 1, 2, 3, 4]);
    bytes.extend(b"\0\0\0\0IEND\xae\x42\x60\x82");
    bytes
}

fn request() -> ImageRequest {
    ImageRequest {
        prompt: "A cover for a calm playlist".into(),
        timeout: Duration::from_secs(5),
    }
}

fn openai_image(b64: &str) -> Value {
    j!({"created": 1, "data": [{"b64_json": b64}], "usage": {"total_tokens": 10}})
}

#[tokio::test]
async fn openai_generates_a_square_image_in_base64() {
    let server =
        FakeServer::start(vec![json(200, &openai_image(&STANDARD.encode(png(1024))))]).await;
    let image = OpenAiImages::new(&server.url, "sk-test", "gpt-image-1")
        .generate(&request())
        .await
        .unwrap();
    assert_eq!(
        (image.format, image.width, image.height, image.bytes),
        (ImageFormat::Png, 1024, 1024, png(1024))
    );

    let sent = server.request();
    assert_eq!(
        (sent.method.as_str(), sent.uri.as_str()),
        ("POST", "/images/generations")
    );
    assert_eq!(sent.header("authorization"), Some("Bearer sk-test"));
    // GPT image models refuse response_format: they always answer in base64.
    assert_eq!(
        sent.body,
        j!({"model": "gpt-image-1", "prompt": "A cover for a calm playlist", "n": 1, "size": "1024x1024"})
    );
}

#[tokio::test]
async fn dall_e_is_asked_for_base64() {
    let server =
        FakeServer::start(vec![json(200, &openai_image(&STANDARD.encode(png(1024))))]).await;
    OpenAiImages::new(&server.url, "sk-test", "dall-e-3")
        .generate(&request())
        .await
        .unwrap();
    assert_eq!(server.request().body["response_format"], "b64_json");
}

#[tokio::test]
async fn openai_refusals_and_broken_images() {
    let blocked = j!({"error": {"message": "Your request was rejected by the safety system.", "type": "image_generation_user_error", "code": "moderation_blocked"}});
    let cases = [
        (json(400, &blocked), AiError::Refused),
        (
            json(200, &openai_image(&STANDARD.encode(&png(1024)[..30]))),
            AiError::InvalidOutput,
        ),
        (json(200, &openai_image("%%%")), AiError::InvalidOutput),
        (
            json(200, &j!({"data": [{"url": "https://example.com/a.png"}]})),
            AiError::Provider {
                status: 200,
                message: "the answer has no image".into(),
            },
        ),
    ];
    for (reply, expected) in cases {
        let server = FakeServer::start(vec![reply]).await;
        let answer = OpenAiImages::new(&server.url, "sk-test", "gpt-image-1")
            .generate(&request())
            .await;
        assert_eq!(answer, Err(expected));
    }
}

#[tokio::test]
async fn openai_lists_only_image_models() {
    let list = j!({"data": [{"id": "gpt-5"}, {"id": "gpt-image-1"}, {"id": "dall-e-3"}, {"id": "whisper-1"}]});
    let server = FakeServer::start(vec![json(200, &list)]).await;
    let models = OpenAiImages::new(&server.url, "sk-test", "gpt-image-1")
        .models()
        .await;
    assert_eq!(
        models,
        Ok(vec!["dall-e-3".to_owned(), "gpt-image-1".to_owned()])
    );
    assert_eq!(server.request().uri, "/models");
}

fn gemini(server: &FakeServer) -> GeminiImages {
    GeminiImages::new(&server.url, "g-key", "models/gemini-image-x")
}

#[tokio::test]
async fn gemini_generates_an_image_with_generate_content() {
    let parts = j!([{"text": "Here is your cover."}, {"inlineData": {"mimeType": "image/png", "data": STANDARD.encode(png(1024))}}]);
    let answer = j!({"candidates": [{"content": {"role": "model", "parts": parts}, "finishReason": "STOP"}]});
    let server = FakeServer::start(vec![json(200, &answer)]).await;
    let image = gemini(&server).generate(&request()).await.unwrap();
    assert_eq!(
        (image.format, image.width, image.height),
        (ImageFormat::Png, 1024, 1024)
    );

    let sent = server.request();
    assert_eq!(
        (sent.method.as_str(), sent.uri.as_str()),
        ("POST", "/models/gemini-image-x:generateContent")
    );
    assert_eq!(sent.header("x-goog-api-key"), Some("g-key"));
    assert_eq!(
        sent.body,
        j!({"contents": [{"parts": [{"text": "A cover for a calm playlist"}]}],
            "generationConfig": {"responseModalities": ["TEXT", "IMAGE"], "imageConfig": {"aspectRatio": "1:1"}}})
    );
}

#[tokio::test]
async fn gemini_safety_blocks_are_refused() {
    let text_only = j!({"content": {"parts": [{"text": "Sorry"}]}, "finishReason": "STOP"});
    let cases = [
        (
            j!({"promptFeedback": {"blockReason": "SAFETY"}}),
            AiError::Refused,
        ),
        (
            j!({"candidates": [{"finishReason": "IMAGE_SAFETY"}]}),
            AiError::Refused,
        ),
        (
            j!({"candidates": [{"content": {"parts": []}, "finishReason": "PROHIBITED_CONTENT"}]}),
            AiError::Refused,
        ),
        (
            j!({"candidates": [text_only]}),
            AiError::Provider {
                status: 200,
                message: "the answer has no image".into(),
            },
        ),
    ];
    for (answer, expected) in cases {
        let server = FakeServer::start(vec![json(200, &answer)]).await;
        assert_eq!(
            gemini(&server).generate(&request()).await,
            Err(expected),
            "{answer}"
        );
    }
    let invalid_key = j!({"error": {"code": 400, "message": "API key not valid. Please pass a valid API key.", "status": "INVALID_ARGUMENT"}});
    let server = FakeServer::start(vec![json(400, &invalid_key)]).await;
    assert_eq!(
        gemini(&server).generate(&request()).await,
        Err(AiError::InvalidKey)
    );
}

#[tokio::test]
async fn gemini_lists_the_image_models_of_generate_content() {
    let models = j!({"models": [
        {"name": "models/gemini-2.5-flash", "supportedGenerationMethods": ["generateContent"]},
        {"name": "models/gemini-2.5-flash-image", "supportedGenerationMethods": ["generateContent", "countTokens"]},
        {"name": "models/imagen-4.0-generate-001", "supportedGenerationMethods": ["predict"]},
    ]});
    let server = FakeServer::start(vec![json(200, &models)]).await;
    assert_eq!(
        gemini(&server).models().await,
        Ok(vec!["gemini-2.5-flash-image".to_owned()])
    );
    let sent = server.request();
    assert_eq!(sent.uri, "/models?pageSize=1000");
    assert_eq!(sent.header("x-goog-api-key"), Some("g-key"));
}

#[test]
fn keys_stay_out_of_debug() {
    let openai = OpenAiImages::new("https://api.openai.com/v1", "sk-secret", "gpt-image-1");
    let google = GeminiImages::new(GeminiImages::BASE_URL, "g-secret", "gemini-2.5-flash-image");
    assert!(!format!("{openai:?} {google:?}").contains("secret"));
}

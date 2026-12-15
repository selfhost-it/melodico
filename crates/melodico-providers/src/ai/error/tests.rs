use std::time::Duration;

use serde_json::json;

use super::{AiError, from_status};

fn error(status: u16, body: &serde_json::Value) -> AiError {
    from_status(status, None, &body.to_string())
}

#[test]
fn a_wrong_key_is_invalid_key_whatever_the_provider() {
    let openai = json!({"error": {"message": "Incorrect API key provided: sk-ab***yz", "type": "invalid_request_error", "code": "invalid_api_key"}});
    let anthropic = json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}});
    // Google answers 400, in a list on its OpenAI-compatible endpoint.
    let google = json!([{"error": {"code": 400, "message": "API key not valid. Please pass a valid API key.", "status": "INVALID_ARGUMENT",
        "details": [{"@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "API_KEY_INVALID"}]}}]);
    assert_eq!(error(401, &openai), AiError::InvalidKey);
    assert_eq!(error(401, &anthropic), AiError::InvalidKey);
    assert_eq!(error(400, &google), AiError::InvalidKey);
    assert_eq!(error(403, &json!({})), AiError::InvalidKey);
}

#[test]
fn a_used_up_quota_is_not_a_rate_limit() {
    let openai = json!({"error": {"message": "You exceeded your current quota, please check your plan and billing details.", "type": "insufficient_quota", "code": "insufficient_quota"}});
    let anthropic = json!({"type": "error", "error": {"type": "invalid_request_error", "message": "Your credit balance is too low to access the Anthropic API."}});
    assert_eq!(error(429, &openai), AiError::Quota);
    assert_eq!(error(400, &anthropic), AiError::Quota);
    assert_eq!(error(402, &json!({})), AiError::Quota);
}

#[test]
fn too_many_requests_keep_the_wait_the_provider_asks() {
    let body = json!({"error": {"type": "rate_limit_error", "message": "Number of requests has exceeded your rate limit"}}).to_string();
    assert_eq!(
        from_status(429, Some(Duration::from_secs(20)), &body),
        AiError::RateLimited {
            retry_after: Some(Duration::from_secs(20))
        }
    );
    assert_eq!(
        AiError::RateLimited {
            retry_after: Some(Duration::from_secs(20))
        }
        .to_string(),
        "too many requests to the provider: try again in 20 s"
    );
}

#[test]
fn a_google_rate_limit_is_not_a_used_up_quota() {
    // Google's per-minute limit: 429 RESOURCE_EXHAUSTED, the wait in RetryInfo, no Retry-After.
    let google = json!([{"error": {"code": 429, "status": "RESOURCE_EXHAUSTED",
    "message": "You exceeded your current quota, please check your plan and billing details.",
    "details": [
        {"@type": "type.googleapis.com/google.rpc.QuotaFailure", "violations": [{"quotaMetric": "generativelanguage.googleapis.com/generate_content_free_tier_requests"}]},
        {"@type": "type.googleapis.com/google.rpc.RetryInfo", "retryDelay": "33s"}
    ]}}]);
    assert_eq!(
        error(429, &google),
        AiError::RateLimited {
            retry_after: Some(Duration::from_secs(33))
        }
    );
    // A Retry-After header wins; no RetryInfo leaves the wait unknown.
    let body = google.to_string();
    assert_eq!(
        from_status(429, Some(Duration::from_secs(5)), &body),
        AiError::RateLimited {
            retry_after: Some(Duration::from_secs(5))
        }
    );
    assert_eq!(
        error(
            429,
            &json!({"error": {"code": 429, "status": "RESOURCE_EXHAUSTED", "message": "Resource has been exhausted (e.g. check quota)."}})
        ),
        AiError::RateLimited { retry_after: None }
    );
}

#[test]
fn refused_content_timeouts_and_outages() {
    let openai = json!({"error": {"message": "Your request was rejected by the safety system.", "type": "image_generation_user_error", "code": "moderation_blocked"}});
    let dalle = json!({"error": {"code": "content_policy_violation", "message": "rejected"}});
    assert_eq!(error(400, &openai), AiError::Refused);
    assert_eq!(error(400, &dalle), AiError::Refused);
    assert_eq!(error(504, &json!({})), AiError::Timeout);
    assert_eq!(
        error(
            529,
            &json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}})
        ),
        AiError::Unavailable
    );
    assert_eq!(
        from_status(502, None, "<html>Bad gateway</html>"),
        AiError::Unavailable
    );
}

#[test]
fn other_errors_keep_a_short_message_of_the_provider() {
    let body = json!({"error": {"message": "The model `gpt-9` does not exist", "type": "invalid_request_error", "code": "model_not_found"}});
    let err = error(404, &body);
    assert_eq!(
        err,
        AiError::Provider {
            status: 404,
            message: "The model `gpt-9` does not exist".into()
        }
    );
    assert_eq!(err.code(), "provider");
    let AiError::Provider { message, .. } = from_status(400, None, &"é".repeat(1000)) else {
        panic!("a provider error");
    };
    assert_eq!(message.chars().count(), 301);
    // Ollama answers {"error": "<message>"}.
    assert_eq!(
        error(400, &json!({"error": "model 'x' not found"})),
        AiError::Provider {
            status: 400,
            message: "model 'x' not found".into()
        }
    );
}

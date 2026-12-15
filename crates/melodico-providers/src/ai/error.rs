//! Errors of the AI providers, for people: what went wrong, never the key.

#[cfg(test)]
mod tests;

use std::fmt;
use std::time::Duration;

use serde_json::Value;

/// Why a call to an AI provider failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AiError {
    /// The key is wrong, revoked or not allowed to use the model.
    InvalidKey,
    /// The credit or the quota of the key is used up.
    Quota,
    /// Too many requests: the provider asks to wait, for `retry_after` when it says how long.
    RateLimited { retry_after: Option<Duration> },
    /// The provider did not answer in time.
    Timeout,
    /// The provider refused the content (safety filters).
    Refused,
    /// The answer is not what was asked: JSON that does not match the schema, or a broken image.
    InvalidOutput,
    /// The provider cannot be reached, or is down or overloaded.
    Unavailable,
    /// Any other error the provider reported: its HTTP status and its message.
    Provider { status: u16, message: String },
}

impl AiError {
    /// A stable code, for the translations of the web app.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidKey => "invalid_key",
            Self::Quota => "quota",
            Self::RateLimited { .. } => "rate_limited",
            Self::Timeout => "timeout",
            Self::Refused => "refused",
            Self::InvalidOutput => "invalid_output",
            Self::Unavailable => "unavailable",
            Self::Provider { .. } => "provider",
        }
    }
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey => f.write_str("the API key is not valid or may not use this model"),
            Self::Quota => f.write_str("the credit or the quota of the API key is used up"),
            Self::RateLimited {
                retry_after: Some(wait),
            } => write!(
                f,
                "too many requests to the provider: try again in {} s",
                wait.as_secs()
            ),
            Self::RateLimited { retry_after: None } => {
                f.write_str("too many requests to the provider: try again later")
            }
            Self::Timeout => f.write_str("the provider did not answer in time"),
            Self::Refused => f.write_str("the provider refused the content"),
            Self::InvalidOutput => f.write_str("the answer of the provider is not valid"),
            Self::Unavailable => f.write_str("the provider cannot be reached or is unavailable"),
            Self::Provider { status, message } => {
                write!(f, "the provider answered {status}: {message}")
            }
        }
    }
}

impl std::error::Error for AiError {}

/// The longest provider message kept in [`AiError::Provider`].
const MAX_MESSAGE: usize = 300;

/// The error for an HTTP error answer of a provider. `OpenAI`, xAI, Moonshot and Ollama answer
/// `{"error": {"message", "type", "code"}}`, Anthropic `{"error": {"type", "message"}}`, Google
/// `{"error": {"code", "status", "message", "details"}}` or a list of those.
pub(crate) fn from_status(status: u16, retry_after: Option<Duration>, body: &str) -> AiError {
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let error = match &json {
        Value::Array(list) => list.first().unwrap_or(&Value::Null),
        other => other,
    };
    let error = error.get("error").unwrap_or(error);
    let field = |name: &str| match error.get(name) {
        Some(Value::String(s)) => s.to_lowercase(),
        _ => String::new(),
    };
    let message = match error {
        Value::String(s) => s.clone(),
        _ => error["message"].as_str().unwrap_or(body).to_owned(),
    };
    // The kinds: the code and type of OpenAI and Anthropic, the status and reasons of Google.
    let mut kinds = format!("{} {} {}", field("code"), field("type"), field("status"));
    for detail in error["details"].as_array().into_iter().flatten() {
        kinds.push(' ');
        kinds.push_str(&detail["reason"].as_str().unwrap_or("").to_lowercase());
    }
    let lower = message.to_lowercase();
    let any = |text: &str, words: &[&str]| words.iter().any(|w| text.contains(w));

    if matches!(status, 401 | 403)
        || any(
            &kinds,
            &["invalid_api_key", "api_key_invalid", "authentication_error"],
        )
        || any(
            &lower,
            &["api key not valid", "invalid api key", "invalid x-api-key"],
        )
    {
        AiError::InvalidKey
    } else if any(
        &kinds,
        &["content_policy", "moderation", "safety", "content_filter"],
    ) {
        AiError::Refused
    } else if status == 402
        || any(&kinds, &["insufficient_quota", "billing"])
        // Google's per-minute limit is a 429 whose message also says "quota": a rate limit.
        || (status != 429 && any(&lower, &["quota", "credit balance", "billing"]))
    {
        AiError::Quota
    } else if status == 429 {
        AiError::RateLimited {
            retry_after: retry_after.or_else(|| retry_delay(error)),
        }
    } else if matches!(status, 408 | 504) {
        AiError::Timeout
    } else if status >= 500 {
        AiError::Unavailable
    } else {
        AiError::Provider {
            status,
            message: shorten(message.trim()),
        }
    }
}

/// The wait Google asks for in `details[].retryDelay` of its `RetryInfo`, such as `"33s"` or `"0.5s"`.
fn retry_delay(error: &Value) -> Option<Duration> {
    error["details"].as_array()?.iter().find_map(|detail| {
        let seconds = detail["retryDelay"].as_str()?.strip_suffix('s')?;
        Duration::try_from_secs_f64(seconds.parse().ok()?).ok()
    })
}

/// `text` cut to [`MAX_MESSAGE`] characters.
fn shorten(text: &str) -> String {
    match text.char_indices().nth(MAX_MESSAGE) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

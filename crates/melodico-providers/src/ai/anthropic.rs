//! Text models of Anthropic, through its own Messages API.

use melodico_core::ai::Provider;
use melodico_core::metrics::providers::{Call, Operation};
use reqwest::Client;
use serde_json::{Value, json};

use super::http::{self, key_header, unexpected};
use super::{AiError, BoxFuture, TextModel, TextRequest};

/// The version of the API the requests and answers follow.
const VERSION: &str = "2023-06-01";

/// A text model of Anthropic. Structured output uses `output_config.format` (native JSON output
/// constrained by the schema), which the current Claude models support.
pub struct Anthropic {
    /// The URL of the API without `/v1`.
    base: String,
    key: String,
    model: String,
    http: Client,
}

impl std::fmt::Debug for Anthropic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Anthropic")
            .field("base", &self.base)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl Anthropic {
    /// The URL of the API.
    pub const BASE_URL: &str = "https://api.anthropic.com";

    /// A client of `model` with the API key `key` at `base_url`, usually [`Self::BASE_URL`].
    pub fn new(base_url: &str, key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            base: http::trim_url(base_url),
            key: key.into(),
            model: model.into(),
            http: http::client(),
        }
    }

    fn get(&self, path: &str) -> Result<reqwest::RequestBuilder, AiError> {
        self.headers(self.http.get(format!("{}{path}", self.base)))
    }

    fn headers(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::RequestBuilder, AiError> {
        Ok(request
            .header("x-api-key", key_header(&self.key)?)
            .header("anthropic-version", VERSION))
    }

    async fn message(&self, request: &TextRequest, call: &mut Call) -> Result<String, AiError> {
        let body = json!({
            "model": self.model,
            "max_tokens": request.max_tokens,
            "system": request.system,
            "messages": [{"role": "user", "content": request.user}],
            "output_config": {"format": {"type": "json_schema", "schema": request.schema}},
        });
        let post = self.http.post(format!("{}/v1/messages", self.base));
        http::send(
            call,
            self.headers(post)?.timeout(request.timeout).json(&body),
            |answer| {
                if answer["stop_reason"] == "refusal" {
                    return Err(AiError::Refused);
                }
                let blocks = answer["content"]
                    .as_array()
                    .ok_or_else(|| unexpected("content"))?;
                Ok(blocks
                    .iter()
                    .filter(|b| b["type"] == "text")
                    .filter_map(|b| b["text"].as_str())
                    .collect())
            },
        )
        .await
    }

    async fn list_models(&self) -> Result<Vec<String>, AiError> {
        let mut ids = Vec::new();
        let mut after: Option<String> = None;
        loop {
            // Model ids are letters, digits, dots and dashes: nothing to escape in the query.
            let path = match &after {
                Some(after) => format!("/v1/models?limit=1000&after_id={after}"),
                None => "/v1/models?limit=1000".to_owned(),
            };
            after = http::send(
                &mut Call::new(Operation::Models(Provider::Anthropic)),
                self.get(&path)?,
                |page| {
                    let models = page["data"]
                        .as_array()
                        .ok_or_else(|| unexpected("list of models"))?;
                    ids.extend(
                        models
                            .iter()
                            .filter_map(|m| m["id"].as_str().map(str::to_owned)),
                    );
                    match page["last_id"].as_str() {
                        Some(last) if page["has_more"] == Value::Bool(true) => {
                            Ok(Some(last.to_owned()))
                        }
                        _ => Ok(None),
                    }
                },
            )
            .await?;
            if after.is_none() {
                break;
            }
        }
        ids.sort();
        Ok(ids)
    }
}

impl TextModel for Anthropic {
    fn provider(&self) -> Provider {
        Provider::Anthropic
    }

    fn attempt<'a>(
        &'a self,
        request: &'a TextRequest,
        call: &'a mut Call,
    ) -> BoxFuture<'a, Result<String, AiError>> {
        Box::pin(self.message(request, call))
    }

    fn models(&self) -> BoxFuture<'_, Result<Vec<String>, AiError>> {
        Box::pin(self.list_models())
    }
}

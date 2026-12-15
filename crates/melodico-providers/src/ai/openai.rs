//! Text models with an OpenAI-compatible API: `OpenAI`, xAI, Moonshot, Google Gemini and Ollama.

use reqwest::Client;
use serde_json::{Value, json};

use super::http::{self, Auth, unexpected};
use super::{AiError, BoxFuture, TextModel, TextRequest};

/// A provider with an OpenAI-compatible chat API, and what differs between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    OpenAi,
    /// xAI (Grok).
    Xai,
    /// Moonshot (Kimi).
    Moonshot,
    /// Google Gemini, through its OpenAI-compatible endpoint.
    Gemini,
    /// A self-hosted Ollama server: its URL, with a token or credentials when a proxy asks for them.
    Ollama,
}

impl Preset {
    /// The base URL of the API, or `None` for Ollama, whose URL the admin enters.
    pub fn base_url(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("https://api.openai.com/v1"),
            Self::Xai => Some("https://api.x.ai/v1"),
            Self::Moonshot => Some("https://api.moonshot.ai/v1"),
            Self::Gemini => Some("https://generativelanguage.googleapis.com/v1beta/openai"),
            Self::Ollama => None,
        }
    }

    /// Whether the provider takes `response_format` of type `json_schema`; the others get JSON mode
    /// and the schema in the instructions.
    fn json_schema(self) -> bool {
        self != Self::Moonshot
    }

    /// The field of the token limit: `OpenAI` and xAI deprecated `max_tokens`, and the reasoning
    /// models of `OpenAI` refuse it.
    fn max_tokens_field(self) -> &'static str {
        match self {
            Self::OpenAi | Self::Xai => "max_completion_tokens",
            _ => "max_tokens",
        }
    }
}

/// A text model of an OpenAI-compatible provider.
#[derive(Debug)]
pub struct OpenAiCompatible {
    preset: Preset,
    /// The base of the OpenAI-compatible paths (`/chat/completions`, `/models`).
    api: String,
    /// The URL of the Ollama server, for its own `/api/tags`.
    ollama: Option<String>,
    auth: Auth,
    model: String,
    http: Client,
}

impl OpenAiCompatible {
    /// A client of `model` at `base_url`: [`Preset::base_url`], or for Ollama the URL of the
    /// server (for example `http://ollama:11434`).
    pub fn new(preset: Preset, base_url: &str, auth: Auth, model: impl Into<String>) -> Self {
        let base = http::trim_url(base_url);
        let (api, ollama) = if preset == Preset::Ollama {
            (format!("{base}/v1"), Some(base))
        } else {
            (base, None)
        };
        Self {
            preset,
            api,
            ollama,
            auth,
            model: model.into(),
            http: http::client(),
        }
    }

    fn body(&self, request: &TextRequest) -> Value {
        let mut system = request.system.clone();
        let format = if self.preset.json_schema() {
            json!({
                "type": "json_schema",
                "json_schema": {"name": request.schema_name, "schema": request.schema, "strict": true},
            })
        } else {
            system.push_str(
                "\n\nAnswer with one JSON object only, valid against this JSON Schema:\n",
            );
            system.push_str(&request.schema.to_string());
            json!({"type": "json_object"})
        };
        let mut body = json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": request.user},
            ],
            "response_format": format,
        });
        body[self.preset.max_tokens_field()] = request.max_tokens.into();
        body
    }

    async fn chat(&self, request: &TextRequest) -> Result<String, AiError> {
        let post = self.http.post(format!("{}/chat/completions", self.api));
        let post = self
            .auth
            .apply(post)
            .timeout(request.timeout)
            .json(&self.body(request));
        let answer = http::send(post).await?;
        let choice = &answer["choices"][0];
        if choice["message"]["refusal"].is_string() || choice["finish_reason"] == "content_filter" {
            return Err(AiError::Refused);
        }
        choice["message"]["content"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| unexpected("message content"))
    }

    async fn list_models(&self) -> Result<Vec<String>, AiError> {
        let listed = self
            .list(&format!("{}/models", self.api), "data", "id")
            .await;
        match (&self.ollama, listed) {
            // Older Ollama servers have no /v1/models.
            (Some(ollama), Err(_)) => {
                self.list(&format!("{ollama}/api/tags"), "models", "name")
                    .await
            }
            (_, listed) => listed,
        }
    }

    /// The `field` of each item of the list `key` of the answer to `GET url`, sorted.
    async fn list(&self, url: &str, key: &str, field: &str) -> Result<Vec<String>, AiError> {
        let answer = http::send(self.auth.apply(self.http.get(url))).await?;
        let mut ids: Vec<String> = answer[key]
            .as_array()
            .ok_or_else(|| unexpected("list of models"))?
            .iter()
            .filter_map(|m| m[field].as_str().map(str::to_owned))
            .collect();
        ids.sort();
        Ok(ids)
    }
}

impl TextModel for OpenAiCompatible {
    fn complete<'a>(&'a self, request: &'a TextRequest) -> BoxFuture<'a, Result<String, AiError>> {
        Box::pin(self.chat(request))
    }

    fn models(&self) -> BoxFuture<'_, Result<Vec<String>, AiError>> {
        Box::pin(self.list_models())
    }
}

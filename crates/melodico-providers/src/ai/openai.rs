//! Text models with an OpenAI-compatible API: `OpenAI`, xAI, Moonshot, Google Gemini and Ollama.

use melodico_core::ai::Provider;
use melodico_core::metrics::providers::{Call, Operation};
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
    fn provider(self) -> Provider {
        match self {
            Self::OpenAi => Provider::OpenAi,
            Self::Xai => Provider::Xai,
            Self::Moonshot => Provider::Moonshot,
            Self::Gemini => Provider::Google,
            Self::Ollama => Provider::Ollama,
        }
    }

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

// Google lists image, audio and text models on the same endpoint, without a structured
// output capability flag. Offer the general Gemini families and their releases only.
// Strip the resource prefix for comparison alone: chat uses the exact ID from the catalog.
fn gemini_text_model(id: &str) -> bool {
    fn digits(part: &str) -> bool {
        !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())
    }

    let id = id.strip_prefix("models/").unwrap_or(id);
    let Some(name) = id.strip_prefix("gemini-") else {
        return false;
    };
    if matches!(name, "flash-latest" | "flash-lite-latest" | "pro-latest") {
        return true;
    }
    let Some((version, variant)) = name.split_once('-') else {
        return false;
    };
    if !version.split('.').all(digits) {
        return false;
    }
    ["flash-lite", "flash", "pro"].into_iter().any(|base| {
        if variant == base {
            return true;
        }
        let Some(release) = variant.strip_prefix(base).and_then(|s| s.strip_prefix('-')) else {
            return false;
        };
        matches!(release, "preview" | "latest")
            || digits(release)
            || release
                .strip_prefix("preview-")
                .is_some_and(|date| date.split('-').all(digits))
    })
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

    async fn chat(&self, request: &TextRequest, call: &mut Call) -> Result<String, AiError> {
        let post = self.http.post(format!("{}/chat/completions", self.api));
        let post = self
            .auth
            .apply(post)
            .timeout(request.timeout)
            .json(&self.body(request));
        http::send(call, post, |answer| {
            let choice = &answer["choices"][0];
            if choice["message"]["refusal"].is_string()
                || choice["finish_reason"] == "content_filter"
            {
                return Err(AiError::Refused);
            }
            choice["message"]["content"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| unexpected("message content"))
        })
        .await
    }

    async fn list_models(&self) -> Result<Vec<String>, AiError> {
        let mut call = Call::new(Operation::Models(self.preset.provider()));
        let listed = self
            .list(&mut call, &format!("{}/models", self.api), "data", "id")
            .await;
        match (&self.ollama, listed) {
            // Older Ollama servers have no /v1/models.
            (Some(ollama), Err(_)) => {
                self.list(&mut call, &format!("{ollama}/api/tags"), "models", "name")
                    .await
            }
            (_, listed) => listed,
        }
    }

    /// The `field` of each item of the list `key` of the answer to `GET url`, sorted.
    async fn list(
        &self,
        call: &mut Call,
        url: &str,
        key: &str,
        field: &str,
    ) -> Result<Vec<String>, AiError> {
        http::send(call, self.auth.apply(self.http.get(url)), |answer| {
            let models = answer[key]
                .as_array()
                .ok_or_else(|| unexpected("list of models"))?;
            let mut ids = Vec::new();
            for model in models {
                let id = model[field].as_str();
                if self.preset == Preset::Gemini {
                    // A partial catalog could falsely mark a saved assignment as missing.
                    let id = id
                        .filter(|id| !id.trim().is_empty())
                        .ok_or_else(|| unexpected("Google model ID"))?;
                    if !gemini_text_model(id) {
                        continue;
                    }
                }
                if let Some(id) = id {
                    ids.push(id.to_owned());
                }
            }
            ids.sort();
            Ok(ids)
        })
        .await
    }
}

impl TextModel for OpenAiCompatible {
    fn provider(&self) -> Provider {
        self.preset.provider()
    }

    fn attempt<'a>(
        &'a self,
        request: &'a TextRequest,
        call: &'a mut Call,
    ) -> BoxFuture<'a, Result<String, AiError>> {
        Box::pin(self.chat(request, call))
    }

    fn models(&self) -> BoxFuture<'_, Result<Vec<String>, AiError>> {
        Box::pin(self.list_models())
    }
}

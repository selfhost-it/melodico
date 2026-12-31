//! Image generation with the Images API of `OpenAI`.

use melodico_core::ai::Provider;
use melodico_core::metrics::providers::{Call, Operation};
use reqwest::Client;
use serde_json::json;

use super::http::{self, Auth, unexpected};
use super::{AiError, BoxFuture, Image, ImageModel, ImageRequest};

/// An image model of `OpenAI` (`gpt-image-*`, `dall-e-*`).
#[derive(Debug)]
pub struct OpenAiImages {
    api: String,
    auth: Auth,
    model: String,
    http: Client,
}

impl OpenAiImages {
    /// A client of `model` with the API key `key` at `base_url`, usually
    /// `Preset::OpenAi.base_url()`.
    pub fn new(base_url: &str, key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            api: http::trim_url(base_url),
            auth: Auth::Bearer(key.into()),
            model: model.into(),
            http: http::client(),
        }
    }

    async fn image(&self, request: &ImageRequest) -> Result<Image, AiError> {
        let mut body =
            json!({"model": self.model, "prompt": request.prompt, "n": 1, "size": "1024x1024"});
        // The GPT image models always answer in base64 and refuse response_format; DALL·E answers
        // with a URL unless asked.
        if self.model.starts_with("dall-e") {
            body["response_format"] = "b64_json".into();
        }
        let post = self.http.post(format!("{}/images/generations", self.api));
        http::send(
            &mut Call::new(Operation::OpenAiImage),
            self.auth.apply(post).timeout(request.timeout).json(&body),
            |answer| {
                let data = answer["data"][0]["b64_json"]
                    .as_str()
                    .ok_or_else(|| unexpected("image"))?;
                Image::from_base64(data)
            },
        )
        .await
    }

    async fn list_models(&self) -> Result<Vec<String>, AiError> {
        http::send(
            &mut Call::new(Operation::Models(Provider::OpenAi)),
            self.auth
                .apply(self.http.get(format!("{}/models", self.api))),
            |answer| {
                let mut ids: Vec<String> = answer["data"]
                    .as_array()
                    .ok_or_else(|| unexpected("list of models"))?
                    .iter()
                    .filter_map(|m| m["id"].as_str())
                    .filter(|id| id.starts_with("gpt-image") || id.starts_with("dall-e"))
                    .map(str::to_owned)
                    .collect();
                ids.sort();
                Ok(ids)
            },
        )
        .await
    }
}

impl ImageModel for OpenAiImages {
    fn generate<'a>(&'a self, request: &'a ImageRequest) -> BoxFuture<'a, Result<Image, AiError>> {
        Box::pin(self.image(request))
    }

    fn models(&self) -> BoxFuture<'_, Result<Vec<String>, AiError>> {
        Box::pin(self.list_models())
    }
}

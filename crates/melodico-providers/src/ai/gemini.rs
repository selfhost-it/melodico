//! Image generation with the Gemini API of Google (`generateContent` of the Gemini image models).

use melodico_core::ai::Provider;
use melodico_core::metrics::providers::{Call, Operation};
use reqwest::Client;
use serde_json::{Value, json};

use super::http::{self, key_header, unexpected};
use super::{AiError, BoxFuture, Image, ImageModel, ImageRequest};

/// An image model of the Gemini API, such as `gemini-2.5-flash-image`.
pub struct GeminiImages {
    api: String,
    key: String,
    /// The model id without the `models/` prefix of the API.
    model: String,
    http: Client,
}

impl std::fmt::Debug for GeminiImages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeminiImages")
            .field("api", &self.api)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl GeminiImages {
    /// The URL of the API.
    pub const BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";

    /// A client of `model` with the API key `key` at `base_url`, usually [`Self::BASE_URL`].
    pub fn new(base_url: &str, key: impl Into<String>, model: &str) -> Self {
        Self {
            api: http::trim_url(base_url),
            key: key.into(),
            model: model.trim_start_matches("models/").to_owned(),
            http: http::client(),
        }
    }

    async fn image(&self, request: &ImageRequest) -> Result<Image, AiError> {
        let body = json!({
            "contents": [{"parts": [{"text": request.prompt}]}],
            "generationConfig": {
                "responseModalities": ["TEXT", "IMAGE"],
                "imageConfig": {"aspectRatio": "1:1"},
            },
        });
        let post = self.http.post(format!(
            "{}/models/{}:generateContent",
            self.api, self.model
        ));
        let post = post.header("x-goog-api-key", key_header(&self.key)?);
        http::send(
            &mut Call::new(Operation::GoogleImage),
            post.timeout(request.timeout).json(&body),
            |answer| {
                let candidate = &answer["candidates"][0];
                let image = candidate["content"]["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find_map(|part| part["inlineData"]["data"].as_str());
                match image {
                    Some(data) => Image::from_base64(data),
                    None if refused(answer, candidate) => Err(AiError::Refused),
                    None => Err(unexpected("image")),
                }
            },
        )
        .await
    }

    async fn list_models(&self) -> Result<Vec<String>, AiError> {
        // A page of 1000 holds every model: Google lists far fewer.
        let get = self.http.get(format!("{}/models?pageSize=1000", self.api));
        http::send(
            &mut Call::new(Operation::Models(Provider::Google)),
            get.header("x-goog-api-key", key_header(&self.key)?),
            |answer| {
                let mut ids: Vec<String> = answer["models"]
                    .as_array()
                    .ok_or_else(|| unexpected("list of models"))?
                    .iter()
                    .filter(|m| {
                        let methods = m["supportedGenerationMethods"].as_array();
                        methods.is_some_and(|all| all.iter().any(|x| x == "generateContent"))
                    })
                    .filter_map(|m| m["name"].as_str()?.strip_prefix("models/"))
                    .filter(|id| id.contains("image"))
                    .map(str::to_owned)
                    .collect();
                ids.sort();
                Ok(ids)
            },
        )
        .await
    }
}

/// Whether the safety filters stopped the prompt or the image: a block reason for the prompt, no
/// candidate, or a candidate that ended for safety, prohibited content, a blocklist, personal data
/// or recitation.
fn refused(answer: &Value, candidate: &Value) -> bool {
    let reason = candidate["finishReason"].as_str().unwrap_or("");
    answer["promptFeedback"]["blockReason"].is_string()
        || candidate.is_null()
        || ["SAFETY", "PROHIBITED", "BLOCKLIST", "SPII", "RECITATION"]
            .iter()
            .any(|r| reason.contains(r))
}

impl ImageModel for GeminiImages {
    fn generate<'a>(&'a self, request: &'a ImageRequest) -> BoxFuture<'a, Result<Image, AiError>> {
        Box::pin(self.image(request))
    }

    fn models(&self) -> BoxFuture<'_, Result<Vec<String>, AiError>> {
        Box::pin(self.list_models())
    }
}

//! Clients of the AI providers: text models that answer in JSON and image generators.
//! melodico calls them only when a user uses an AI feature. See docs/ai.md.

mod anthropic;
mod error;
mod gemini;
mod http;
mod image;
mod json;
mod openai;
mod openai_images;

use std::pin::Pin;
use std::time::Duration;

use melodico_core::{
    ai::Provider,
    metrics::providers::{Call, Operation, Outcome},
};

pub use anthropic::Anthropic;
pub use error::AiError;
pub use gemini::GeminiImages;
pub use http::Auth;
pub use image::{Image, ImageFormat};
pub use json::complete_json;
pub use openai::{OpenAiCompatible, Preset};
pub use openai_images::OpenAiImages;

/// The future of a provider call: boxed, so the traits work as `dyn TextModel` and `dyn ImageModel`.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A request to a text model, whose answer is a JSON value matching `schema`.
#[derive(Clone, Debug)]
pub struct TextRequest {
    /// The instructions.
    pub system: String,
    /// The data to work on.
    pub user: String,
    /// The name of the schema: ASCII letters, digits, `_` and `-`, at most 64 characters.
    pub schema_name: String,
    /// The JSON Schema of the answer. Strict structured output needs an object at the root, every
    /// property in `required` and `"additionalProperties": false` on every object.
    pub schema: serde_json::Value,
    /// The most tokens the model may write.
    pub max_tokens: u32,
    /// How long the whole call may take.
    pub timeout: Duration,
}

/// A model that writes text: one provider, one key, one model.
pub trait TextModel: Send + Sync {
    /// The text of the answer, which should be JSON matching `request.schema`. [`complete_json`]
    /// parses and validates it.
    fn complete<'a>(&'a self, request: &'a TextRequest) -> BoxFuture<'a, Result<String, AiError>> {
        Box::pin(async move {
            let mut call = Call::new(Operation::Text(self.provider()));
            let text = self.attempt(request, &mut call).await?;
            call.end(Outcome::Ok);
            Ok(text)
        })
    }

    fn provider(&self) -> Provider;

    /// A successful text reply stays open until the caller validates its schema.
    fn attempt<'a>(
        &'a self,
        request: &'a TextRequest,
        call: &'a mut Call,
    ) -> BoxFuture<'a, Result<String, AiError>>;

    /// The ids of the models the key can use, read from the provider.
    fn models(&self) -> BoxFuture<'_, Result<Vec<String>, AiError>>;
}

/// A request to an image generator: one square image of 1024×1024 pixels.
#[derive(Clone, Debug)]
pub struct ImageRequest {
    pub prompt: String,
    /// How long the whole call may take.
    pub timeout: Duration,
}

/// A model that generates images: one provider, one key, one model.
pub trait ImageModel: Send + Sync {
    /// The generated image, decoded and checked to be a whole PNG or JPEG.
    fn generate<'a>(&'a self, request: &'a ImageRequest) -> BoxFuture<'a, Result<Image, AiError>>;

    /// The ids of the image models the key can use, read from the provider.
    fn models(&self) -> BoxFuture<'_, Result<Vec<String>, AiError>>;
}

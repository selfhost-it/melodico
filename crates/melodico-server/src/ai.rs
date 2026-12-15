//! The AI providers that the environment configures and the clients of their
//! models. The keys stay here: never in a response or a log. See docs/ai.md.

pub(crate) mod admin;
pub mod call;

use std::collections::BTreeMap;
use std::sync::Arc;

use melodico_core::ai::Provider;
use melodico_core::config::{self, read_secret};
use melodico_providers::ai::{
    Anthropic, Auth, GeminiImages, ImageModel, OpenAiCompatible, OpenAiImages, Preset, TextModel,
};

/// Where a provider answers and how melodico signs in.
#[derive(Clone, Debug)]
pub struct Endpoint {
    /// The base URL of the API: `None` for the provider's own; the server of Ollama; a fake server
    /// in tests.
    pub url: Option<String>,
    pub auth: Auth,
}

/// The configured providers. Clones share them.
#[derive(Clone, Debug, Default)]
pub struct Ai(Arc<BTreeMap<Provider, Endpoint>>);

impl Ai {
    pub fn new(endpoints: impl IntoIterator<Item = (Provider, Endpoint)>) -> Ai {
        Ai(Arc::new(endpoints.into_iter().collect()))
    }

    /// The providers whose key the configuration gives, read from the variables or the files. A
    /// file that cannot be read stops the start; the error never holds a key.
    pub fn from_config(config: &config::Ai) -> Result<Ai, String> {
        let keys = [
            (Provider::OpenAi, &config.openai),
            (Provider::Google, &config.google),
            (Provider::Anthropic, &config.anthropic),
            (Provider::Xai, &config.xai),
            (Provider::Moonshot, &config.moonshot),
        ];
        let mut endpoints = BTreeMap::new();
        for (provider, key) in keys {
            let Some(key) = key else { continue };
            let file_key = format!("ai.{}.api_key_file", provider.as_str());
            if let Some(key) =
                read_secret(key.api_key.as_ref(), key.api_key_file.as_deref(), &file_key)?
            {
                let auth = Auth::Bearer(key);
                endpoints.insert(provider, Endpoint { url: None, auth });
            }
        }
        if let Some(ollama) = &config.ollama
            && let Some(url) = &ollama.url
        {
            let token = read_secret(
                ollama.token.as_ref(),
                ollama.token_file.as_deref(),
                "ai.ollama.token_file",
            )?;
            let password = read_secret(
                ollama.password.as_ref(),
                ollama.password_file.as_deref(),
                "ai.ollama.password_file",
            )?;
            let auth = match (token, &ollama.username, password) {
                (Some(token), _, _) => Auth::Bearer(token),
                (None, Some(user), Some(password)) => Auth::Basic {
                    user: user.clone(),
                    password,
                },
                _ => Auth::None,
            };
            let url = Some(url.as_str().to_owned());
            endpoints.insert(Provider::Ollama, Endpoint { url, auth });
        }
        Ok(Ai::new(endpoints))
    }

    /// True if the environment configures `provider`.
    pub fn is_configured(&self, provider: Provider) -> bool {
        self.0.contains_key(&provider)
    }

    /// The text model `model` of `provider`, if configured.
    pub fn text(&self, provider: Provider, model: &str) -> Option<Box<dyn TextModel>> {
        let endpoint = self.0.get(&provider)?;
        let preset = match provider {
            Provider::Anthropic => {
                let url = endpoint.url(Anthropic::BASE_URL);
                return Some(Box::new(Anthropic::new(&url, endpoint.key(), model)));
            }
            Provider::OpenAi => Preset::OpenAi,
            Provider::Google => Preset::Gemini,
            Provider::Xai => Preset::Xai,
            Provider::Moonshot => Preset::Moonshot,
            Provider::Ollama => Preset::Ollama,
        };
        let url = endpoint.url(preset.base_url().unwrap_or_default());
        let auth = endpoint.auth.clone();
        Some(Box::new(OpenAiCompatible::new(preset, &url, auth, model)))
    }

    /// The image model `model` of `provider`, if configured and if it makes images.
    pub fn image(&self, provider: Provider, model: &str) -> Option<Box<dyn ImageModel>> {
        let endpoint = self.0.get(&provider)?;
        match provider {
            Provider::OpenAi => {
                let url = endpoint.url(Preset::OpenAi.base_url().unwrap_or_default());
                Some(Box::new(OpenAiImages::new(&url, endpoint.key(), model)))
            }
            Provider::Google => {
                let url = endpoint.url(GeminiImages::BASE_URL);
                Some(Box::new(GeminiImages::new(&url, endpoint.key(), model)))
            }
            _ => None,
        }
    }
}

impl Endpoint {
    fn url(&self, default: &str) -> String {
        self.url.clone().unwrap_or_else(|| default.to_owned())
    }

    /// The API key: only providers with a key have a bearer.
    fn key(&self) -> String {
        match &self.auth {
            Auth::Bearer(key) => key.clone(),
            Auth::None | Auth::Basic { .. } => String::new(),
        }
    }
}

//! The AI providers: one per kind, with fixed names, each on when its key is set (Ollama:
//! its URL). The keys come from the environment or from files, never from `melodico.toml`
//!. See docs/configuration.md, "AI providers".

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use url::Url;

use super::Secret;
use super::load::one_source;

/// The secrets of the AI providers, as `load::SECRETS`: the key, its variable, the key of its file.
pub(super) const SECRETS: [(&str, &str, &str); 7] = [
    (
        "ai.openai.api_key",
        "MELODICO_AI__OPENAI__API_KEY",
        "ai.openai.api_key_file",
    ),
    (
        "ai.google.api_key",
        "MELODICO_AI__GOOGLE__API_KEY",
        "ai.google.api_key_file",
    ),
    (
        "ai.anthropic.api_key",
        "MELODICO_AI__ANTHROPIC__API_KEY",
        "ai.anthropic.api_key_file",
    ),
    (
        "ai.xai.api_key",
        "MELODICO_AI__XAI__API_KEY",
        "ai.xai.api_key_file",
    ),
    (
        "ai.moonshot.api_key",
        "MELODICO_AI__MOONSHOT__API_KEY",
        "ai.moonshot.api_key_file",
    ),
    (
        "ai.ollama.token",
        "MELODICO_AI__OLLAMA__TOKEN",
        "ai.ollama.token_file",
    ),
    (
        "ai.ollama.password",
        "MELODICO_AI__OLLAMA__PASSWORD",
        "ai.ollama.password_file",
    ),
];

/// The AI providers; none by default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ai {
    /// `OpenAI`: text and images.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub openai: Option<ApiKey>,
    /// Google Gemini: text and images.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub google: Option<ApiKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anthropic: Option<ApiKey>,
    /// xAI (Grok).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xai: Option<ApiKey>,
    /// Moonshot (Kimi).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moonshot: Option<ApiKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ollama: Option<Ollama>,
}

/// The API key of a provider.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ApiKey {
    /// From `MELODICO_AI__<PROVIDER>__API_KEY` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<Secret>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_file: Option<PathBuf>,
}

/// A self-hosted Ollama server, with a token or a user and password when a proxy asks for them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ollama {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<Url>,
    /// From `MELODICO_AI__OLLAMA__TOKEN` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<Secret>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_file: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// From `MELODICO_AI__OLLAMA__PASSWORD` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<Secret>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password_file: Option<PathBuf>,
}

impl Ai {
    /// True when no provider is set: the printed configuration leaves the section out.
    pub fn is_empty(&self) -> bool {
        self == &Ai::default()
    }

    /// Each secret from one source; Ollama with its URL, and a token or a user and password.
    pub(super) fn check(&self) -> Result<(), String> {
        let keys = [
            &self.openai,
            &self.google,
            &self.anthropic,
            &self.xai,
            &self.moonshot,
        ];
        for (key, secret) in keys.into_iter().zip(SECRETS) {
            if let Some(key) = key {
                one_source(
                    key.api_key.is_some(),
                    key.api_key_file.is_some(),
                    false,
                    secret,
                )?;
            }
        }
        let Some(ollama) = &self.ollama else {
            return Ok(());
        };
        one_source(
            ollama.token.is_some(),
            ollama.token_file.is_some(),
            false,
            SECRETS[5],
        )?;
        one_source(
            ollama.password.is_some(),
            ollama.password_file.is_some(),
            false,
            SECRETS[6],
        )?;
        let token = ollama.token.is_some() || ollama.token_file.is_some();
        let password = ollama.password.is_some() || ollama.password_file.is_some();
        if ollama.url.is_none() {
            return Err("ai.ollama.url: missing: set MELODICO_AI__OLLAMA__URL".to_owned());
        }
        if token && (password || ollama.username.is_some()) {
            return Err(
                "ai.ollama: set the token or the username and password, not both".to_owned(),
            );
        }
        if ollama.username.is_some() != password {
            return Err("ai.ollama: set both the username and the password".to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

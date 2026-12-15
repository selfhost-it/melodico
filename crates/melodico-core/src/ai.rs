//! The AI settings in the database: the costs accepted for each provider and the provider
//! and model of each function. The keys of the providers are never here: they live in the
//! environment. See docs/ai.md.

use serde::{Deserialize, Serialize};

use crate::db::Db;

/// An AI provider, with its fixed name in the environment and in the API.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    utoipa::ToSchema,
)]
#[serde(rename_all = "lowercase")]
#[schema(as = AiProviderName)]
pub enum Provider {
    /// `OpenAI`: text and images.
    #[serde(rename = "openai")]
    OpenAi,
    /// Google Gemini: text and images.
    Google,
    Anthropic,
    /// xAI (Grok).
    Xai,
    /// Moonshot (Kimi).
    Moonshot,
    /// A self-hosted Ollama server.
    Ollama,
}

impl Provider {
    pub const ALL: [Provider; 6] = [
        Provider::OpenAi,
        Provider::Google,
        Provider::Anthropic,
        Provider::Xai,
        Provider::Moonshot,
        Provider::Ollama,
    ];

    /// The name in the database, the API and the environment (`MELODICO_AI__OPENAI__…`).
    pub fn as_str(self) -> &'static str {
        match self {
            Provider::OpenAi => "openai",
            Provider::Google => "google",
            Provider::Anthropic => "anthropic",
            Provider::Xai => "xai",
            Provider::Moonshot => "moonshot",
            Provider::Ollama => "ollama",
        }
    }

    pub fn parse(name: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.as_str() == name)
    }

    /// True if the provider generates images: `OpenAI` and Google only.
    pub fn images(self) -> bool {
        matches!(self, Provider::OpenAi | Provider::Google)
    }
}

/// An AI function: what a feature asks a model.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[schema(as = AiFunctionName)]
pub enum Function {
    /// Matching tracks with Deezer when title, file name and duration are not enough.
    TrackMatch,
    /// A smart playlist from a description.
    SmartFromText,
    /// The prompt of a generated playlist cover.
    CoverPrompt,
    /// The generated playlist cover: an image.
    CoverImage,
}

impl Function {
    pub const ALL: [Function; 4] = [
        Function::TrackMatch,
        Function::SmartFromText,
        Function::CoverPrompt,
        Function::CoverImage,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Function::TrackMatch => "track_match",
            Function::SmartFromText => "smart_from_text",
            Function::CoverPrompt => "cover_prompt",
            Function::CoverImage => "cover_image",
        }
    }

    pub fn parse(name: &str) -> Option<Function> {
        Function::ALL.into_iter().find(|f| f.as_str() == name)
    }

    /// True if the function generates an image; the others ask a text model.
    pub fn image(self) -> bool {
        self == Function::CoverImage
    }
}

/// Who accepted the costs of a provider, and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CostAck {
    pub provider: Provider,
    /// The admin, or `None` once deleted.
    pub user_id: Option<i64>,
    pub username: Option<String>,
    /// Unix seconds.
    pub at: i64,
}

/// The provider and model of a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub function: Function,
    pub provider: Provider,
    pub model: String,
}

/// Every provider whose costs were accepted.
pub async fn acks(db: &Db) -> sqlx::Result<Vec<CostAck>> {
    let rows = sqlx::query!(
        r#"SELECT a.provider, a.user_id, u.username AS "username?", a.at
           FROM ai_cost_acks a LEFT JOIN users u ON u.id = a.user_id ORDER BY a.provider"#
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            Some(CostAck {
                provider: Provider::parse(&row.provider)?,
                user_id: row.user_id,
                username: row.username,
                at: row.at,
            })
        })
        .collect())
}

/// True if the costs of `provider` were accepted.
pub async fn accepted(db: &Db, provider: Provider) -> sqlx::Result<bool> {
    let name = provider.as_str();
    let row = sqlx::query_scalar!("SELECT 1 FROM ai_cost_acks WHERE provider = ?", name)
        .fetch_optional(db.read())
        .await?;
    Ok(row.is_some())
}

/// Records that the admin `user_id` accepted the costs of `provider` at `at`; an acceptance
/// already there stays as it is.
pub async fn accept(db: &Db, provider: Provider, user_id: i64, at: i64) -> sqlx::Result<()> {
    let name = provider.as_str();
    sqlx::query!(
        "INSERT INTO ai_cost_acks (provider, user_id, at) VALUES (?, ?, ?)
         ON CONFLICT (provider) DO NOTHING",
        name,
        user_id,
        at
    )
    .execute(db.write())
    .await?;
    Ok(())
}

/// Takes the acceptance back: the functions stop using `provider` until it is accepted again.
pub async fn revoke(db: &Db, provider: Provider) -> sqlx::Result<()> {
    let name = provider.as_str();
    sqlx::query!("DELETE FROM ai_cost_acks WHERE provider = ?", name)
        .execute(db.write())
        .await?;
    Ok(())
}

/// The provider and model of every function that has them.
pub async fn assignments(db: &Db) -> sqlx::Result<Vec<Assignment>> {
    let rows = sqlx::query!("SELECT function, provider, model FROM ai_functions")
        .fetch_all(db.read())
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            Some(Assignment {
                function: Function::parse(&row.function)?,
                provider: Provider::parse(&row.provider)?,
                model: row.model,
            })
        })
        .collect())
}

/// The provider and model of `function`, if set.
pub async fn assignment(db: &Db, function: Function) -> sqlx::Result<Option<Assignment>> {
    let all = assignments(db).await?;
    Ok(all.into_iter().find(|a| a.function == function))
}

/// Sets the provider and model of `function`. The caller checks that the provider may be used.
pub async fn assign(
    db: &Db,
    function: Function,
    provider: Provider,
    model: &str,
) -> sqlx::Result<()> {
    let (function, provider) = (function.as_str(), provider.as_str());
    sqlx::query!(
        "INSERT INTO ai_functions (function, provider, model) VALUES (?, ?, ?)
         ON CONFLICT (function) DO UPDATE SET provider = excluded.provider, model = excluded.model",
        function,
        provider,
        model
    )
    .execute(db.write())
    .await?;
    Ok(())
}

/// Turns `function` off.
pub async fn unassign(db: &Db, function: Function) -> sqlx::Result<()> {
    let function = function.as_str();
    sqlx::query!("DELETE FROM ai_functions WHERE function = ?", function)
        .execute(db.write())
        .await?;
    Ok(())
}

pub mod usage;

#[cfg(test)]
mod tests;

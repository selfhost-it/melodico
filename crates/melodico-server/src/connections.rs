//! `GET /api/admin/connections`: the external services that need a credential, whether it is set and
//! whether the connection works (Settings → Connections): OIDC and the AI providers. Each request checks again: nothing checks at
//! start or by itself. The answer never holds the value of a secret. See docs/settings.md.

use axum::Json;
use axum::extract::State;
use futures_util::future::join_all;
use melodico_core::ai::Provider;
use serde::Serialize;

use crate::AppState;
use crate::auth::RequireAdmin;

/// The variables of sign-in through OIDC, as the environment file gives them.
const OIDC_VARIABLES: [&str; 4] = [
    "MELODICO_PUBLIC_URL",
    "MELODICO_OIDC__ISSUER_URL",
    "MELODICO_OIDC__CLIENT_ID",
    "MELODICO_OIDC__CLIENT_SECRET",
];

/// The variables of each AI provider: the key, or the URL of Ollama; then the optional ones, the
/// credentials of a proxy in front of Ollama.
fn ai_variables(provider: Provider) -> (Vec<&'static str>, Vec<&'static str>) {
    let key = |name| (vec![name], vec![]);
    match provider {
        Provider::OpenAi => key("MELODICO_AI__OPENAI__API_KEY"),
        Provider::Google => key("MELODICO_AI__GOOGLE__API_KEY"),
        Provider::Anthropic => key("MELODICO_AI__ANTHROPIC__API_KEY"),
        Provider::Xai => key("MELODICO_AI__XAI__API_KEY"),
        Provider::Moonshot => key("MELODICO_AI__MOONSHOT__API_KEY"),
        Provider::Ollama => (
            vec!["MELODICO_AI__OLLAMA__URL"],
            vec![
                "MELODICO_AI__OLLAMA__TOKEN",
                "MELODICO_AI__OLLAMA__USERNAME",
                "MELODICO_AI__OLLAMA__PASSWORD",
            ],
        ),
    }
}

/// A service and the state of its connection.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub(crate) struct Connection {
    /// `oidc`: sign-in through Authentik; an AI provider by its name (`openai`, `google`,
    /// `anthropic`, `xai`, `moonshot`, `ollama`).
    pub name: &'static str,
    /// The environment variables that configure it.
    pub variables: Vec<&'static str>,
    /// The variables that a setup may add, as the token, or user name and password, of a proxy in
    /// front of Ollama.
    pub optional_variables: Vec<&'static str>,
    pub state: ConnectionState,
    /// Why the check failed; `null` otherwise.
    pub message: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ConnectionState {
    /// The credential is not set.
    NotConfigured,
    /// The check worked.
    Ok,
    /// The check failed: `message` says why.
    Error,
}

/// `GET /api/admin/connections`: checks each service now. OIDC reads the discovery document again: the
/// provider answers and the application exists. The client secret is not checked: a wrong one shows at
/// the first sign-in. Each configured AI provider lists its models, free and without data; the checks
/// run at once.
#[utoipa::path(
    get,
    path = "/api/admin/connections",
    operation_id = "connections_list",
    tag = "admin",
    responses((status = 200, description = "Each service and its state", body = [Connection]))
)]
pub(crate) async fn list(_: RequireAdmin, State(state): State<AppState>) -> Json<Vec<Connection>> {
    let (oidc, message) = match state.oidc.check().await {
        None => (ConnectionState::NotConfigured, None),
        Some(Ok(())) => (ConnectionState::Ok, None),
        Some(Err(error)) => (ConnectionState::Error, Some(error)),
    };
    let oidc = Connection {
        name: "oidc",
        variables: OIDC_VARIABLES.to_vec(),
        optional_variables: Vec::new(),
        state: oidc,
        message,
    };
    let ai = join_all(Provider::ALL.map(|provider| ai_check(&state, provider))).await;
    Json(std::iter::once(oidc).chain(ai).collect())
}

/// The connection of an AI provider: its list of models, read now.
async fn ai_check(state: &AppState, provider: Provider) -> Connection {
    let (outcome, message) = match state.ai.text(provider, "") {
        None => (ConnectionState::NotConfigured, None),
        Some(model) => match model.models().await {
            Ok(_) => (ConnectionState::Ok, None),
            Err(error) => (ConnectionState::Error, Some(error.to_string())),
        },
    };
    let (variables, optional_variables) = ai_variables(provider);
    Connection {
        name: provider.as_str(),
        variables,
        optional_variables,
        state: outcome,
        message,
    }
}

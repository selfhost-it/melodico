//! The admin API of the AI: the providers and whether their costs were accepted, the
//! models a provider offers, the provider and model of each function. No key ever goes out: the
//! keys live in the environment. See docs/ai.md.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use melodico_core::ai::{self, Function, Provider};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::RequireAdmin;
use crate::error::ApiError;

/// The longest model id.
const MODEL_MAX: usize = 200;

/// The AI as the admin sets it.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = AiSettings)]
pub(crate) struct Settings {
    /// Every provider, configured or not.
    pub providers: Vec<ProviderState>,
    /// Every function.
    pub functions: Vec<FunctionState>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = AiProvider)]
pub(crate) struct ProviderState {
    pub name: Provider,
    /// The environment gives its key (Ollama: its URL).
    pub configured: bool,
    /// It generates images too.
    pub images: bool,
    /// Who accepted that the costs are charged to the key holder, and when; null until then.
    pub costs: Option<Costs>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = AiCosts)]
pub(crate) struct Costs {
    /// The admin who ticked it; null once that user is deleted.
    pub by: Option<String>,
    /// Unix seconds.
    pub at: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = AiFunction)]
pub(crate) struct FunctionState {
    pub name: Function,
    /// It asks an image model; the others a text model.
    pub image: bool,
    /// Null while the function is off.
    pub provider: Option<Provider>,
    pub model: Option<String>,
}

/// Accepting the costs of a provider, or taking it back.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = AiCostsChange)]
pub(crate) struct CostsChange {
    pub accepted: bool,
}

/// The provider and model of a function.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = AiFunctionChange)]
pub(crate) struct FunctionChange {
    pub provider: Provider,
    pub model: String,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ModelsQuery {
    /// `true`: the image models.
    #[serde(default)]
    image: bool,
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", message)
}

/// The settings as they are now.
async fn settings(state: &AppState) -> Result<Settings, ApiError> {
    let acks = ai::acks(&state.db).await.map_err(ApiError::internal)?;
    let assignments = ai::assignments(&state.db)
        .await
        .map_err(ApiError::internal)?;
    let providers = Provider::ALL
        .into_iter()
        .map(|name| ProviderState {
            name,
            configured: state.ai.is_configured(name),
            images: name.images(),
            costs: acks.iter().find(|a| a.provider == name).map(|a| Costs {
                by: a.username.clone(),
                at: a.at,
            }),
        })
        .collect();
    let functions = Function::ALL
        .into_iter()
        .map(|name| {
            let set = assignments.iter().find(|a| a.function == name);
            FunctionState {
                name,
                image: name.image(),
                provider: set.map(|a| a.provider),
                model: set.map(|a| a.model.clone()),
            }
        })
        .collect();
    Ok(Settings {
        providers,
        functions,
    })
}

/// True if a function may use `provider`: configured and its costs accepted.
pub(crate) async fn usable(state: &AppState, provider: Provider) -> Result<bool, ApiError> {
    if !state.ai.is_configured(provider) {
        return Ok(false);
    }
    ai::accepted(&state.db, provider)
        .await
        .map_err(ApiError::internal)
}

/// True if `function` has a provider it may use: the feature `ai_cover` of `GET /api/server/info`
/// for `cover_image`.
pub(crate) async fn function_usable(
    state: &AppState,
    function: Function,
) -> Result<bool, ApiError> {
    match ai::assignment(&state.db, function)
        .await
        .map_err(ApiError::internal)?
    {
        Some(assignment) => usable(state, assignment.provider).await,
        None => Ok(false),
    }
}

/// True if a provider may be used: the feature `ai` of `GET /api/server/info`.
pub(crate) async fn any_usable(state: &AppState) -> Result<bool, ApiError> {
    let acks = ai::acks(&state.db).await.map_err(ApiError::internal)?;
    Ok(acks.iter().any(|a| state.ai.is_configured(a.provider)))
}

/// `GET /api/admin/ai`: the providers, their costs and the function settings.
#[utoipa::path(
    get,
    path = "/api/admin/ai",
    operation_id = "ai_get",
    tag = "admin",
    responses((status = 200, description = "OK", body = Settings))
)]
pub(crate) async fn get(
    _: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Json<Settings>, ApiError> {
    settings(&state).await.map(Json)
}

/// `PUT /api/admin/ai/costs/{provider}`: the admin accepts that the costs of a configured provider
/// are charged to the key holder, or takes it back. Who and when are recorded.
#[utoipa::path(
    put,
    path = "/api/admin/ai/costs/{provider}",
    operation_id = "ai_costs",
    tag = "admin",
    params(("provider" = Provider, Path)),
    request_body = CostsChange,
    responses((status = 200, description = "The settings after the change", body = Settings))
)]
pub(crate) async fn costs(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(provider): Path<Provider>,
    Json(change): Json<CostsChange>,
) -> Result<Json<Settings>, ApiError> {
    if change.accepted {
        if !state.ai.is_configured(provider) {
            return Err(invalid(format!("{}: not configured", provider.as_str())));
        }
        let now = jiff::Timestamp::now().as_second();
        ai::accept(&state.db, provider, admin.user_id, now).await
    } else {
        ai::revoke(&state.db, provider).await
    }
    .map_err(ApiError::internal)?;
    settings(&state).await.map(Json)
}

/// `GET /api/admin/ai/models/{provider}`: the models of a configured provider, read from it now.
/// A failure is a 502 `provider_error` with the reason.
#[utoipa::path(
    get,
    path = "/api/admin/ai/models/{provider}",
    operation_id = "ai_models",
    tag = "admin",
    params(("provider" = Provider, Path), ModelsQuery),
    responses((status = 200, description = "The ids of the models", body = [String]))
)]
pub(crate) async fn models(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(provider): Path<Provider>,
    Query(query): Query<ModelsQuery>,
) -> Result<Json<Vec<String>>, ApiError> {
    let models = if query.image {
        let model = state.ai.image(provider, "");
        let model = model.ok_or_else(|| invalid("no image models for this provider"))?;
        model.models().await
    } else {
        let model = state.ai.text(provider, "");
        let model = model.ok_or_else(|| invalid("not configured"))?;
        model.models().await
    };
    models
        .map(Json)
        .map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, "provider_error", e.to_string()))
}

/// `PUT /api/admin/ai/functions/{function}`: the provider and model of a function. The provider must
/// be configured, its costs accepted, and make images for `cover_image`.
#[utoipa::path(
    put,
    path = "/api/admin/ai/functions/{function}",
    operation_id = "ai_function_set",
    tag = "admin",
    params(("function" = Function, Path)),
    request_body = FunctionChange,
    responses((status = 200, description = "The settings after the change", body = Settings))
)]
pub(crate) async fn assign(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(function): Path<Function>,
    Json(change): Json<FunctionChange>,
) -> Result<Json<Settings>, ApiError> {
    let (provider, model) = (change.provider, change.model.trim());
    if model.is_empty() || model.len() > MODEL_MAX {
        return Err(invalid(format!("model: from 1 to {MODEL_MAX} characters")));
    }
    if !usable(&state, provider).await? {
        return Err(invalid(format!(
            "{}: not configured, or its costs are not accepted",
            provider.as_str()
        )));
    }
    if function.image() && !provider.images() {
        return Err(invalid(format!("{}: makes no images", provider.as_str())));
    }
    ai::assign(&state.db, function, provider, model)
        .await
        .map_err(ApiError::internal)?;
    settings(&state).await.map(Json)
}

/// `DELETE /api/admin/ai/functions/{function}`: turns a function off.
#[utoipa::path(
    delete,
    path = "/api/admin/ai/functions/{function}",
    operation_id = "ai_function_clear",
    tag = "admin",
    params(("function" = Function, Path)),
    responses((status = 200, description = "The settings after the change", body = Settings))
)]
pub(crate) async fn clear(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(function): Path<Function>,
) -> Result<Json<Settings>, ApiError> {
    ai::unassign(&state.db, function)
        .await
        .map_err(ApiError::internal)?;
    settings(&state).await.map(Json)
}

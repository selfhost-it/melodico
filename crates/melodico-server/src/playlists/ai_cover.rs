//! The description of a generated playlist cover, which the user sees and
//! may change before generating, and the generation. The fixed rules on format and style are not
//! part of the prompt the user sees: they end every prompt sent to the image generator
//! (`melodico_core::playlists::prompt`). See docs/ai.md.

use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use melodico_core::ai::Function;
use melodico_core::ai::usage;
use melodico_core::playlists::prompt::{self, PROMPT_MAX};
use melodico_core::playlists::{self, covers::CoverImage, prompt::Language};
use melodico_media::images::playlist::generated;
use melodico_providers::ai::{AiError, ImageRequest, TextRequest, complete_json};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::collages::save;
use crate::AppState;
use crate::ai::call::{Model, call};
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// How long the image model may take. The route runs without the API timeout.
const IMAGE_TIMEOUT: Duration = Duration::from_secs(120);

/// The prompt of a cover, for the user to change.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = CoverPrompt)]
pub(crate) struct CoverPrompt {
    /// Without the fixed rules, which the server adds to every prompt.
    prompt: String,
    /// Written by the text model of `cover_prompt`; false: the draft from the playlist, as the
    /// function has no provider.
    refined: bool,
}

/// The answer of the text model.
#[derive(Deserialize)]
struct Refined {
    prompt: String,
}

/// What the text model of `cover_prompt` gets: the draft, to write again.
fn refine(draft: &str, language: Language) -> TextRequest {
    let language = match language {
        Language::English => "English",
        Language::Italian => "Italian",
    };
    TextRequest {
        system: format!(
            "You write the prompt of an image generator for the cover of a music playlist. \
                 From the draft, write one description of the image: subject, colors, light, \
                 style and the mood of the music, in {language}, in at most 800 characters. Never \
                 ask for text, letters, logos or real people."
        ),
        user: draft.to_owned(),
        schema_name: "cover_prompt".to_owned(),
        schema: json!({
            "type": "object",
            "properties": { "prompt": { "type": "string" } },
            "required": ["prompt"],
            "additionalProperties": false
        }),
        max_tokens: 600,
        // Within the API timeout of 30 s.
        timeout: Duration::from_secs(25),
    }
}

#[derive(Deserialize)]
pub(crate) struct Suggest {
    lang: Option<String>,
}

/// `POST /api/playlists/{id}/cover/prompt`: the prompt of a generated cover of a playlist of the
/// user, from its name, description and main genres; the text model of `cover_prompt` writes it
/// again when the function has a provider. Errors as every AI call (docs/ai.md).
#[utoipa::path(
    post,
    path = "/api/playlists/{id}/cover/prompt",
    operation_id = "playlists_cover_prompt",
    tag = "playlists",
    params(("id" = i64, Path), ("lang" = Option<String>, Query, description = "it or en (default)")),
    responses(
        (status = 422, description = "Unsupported language"),
        (status = 200, description = "OK", body = CoverPrompt),
        (status = 429, description = "A daily limit of the AI is reached"),
        (status = 502, description = "The provider failed"),
        (status = 504, description = "The suggestion timed out"),
    )
)]
pub(crate) async fn prompt(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<Suggest>,
) -> Result<Json<CoverPrompt>, ApiError> {
    let language = match query.lang.as_deref() {
        Some("en") | None => Language::English,
        Some("it") => Language::Italian,
        _ => return Err(playlists::Error::Invalid("lang must be it or en").into()),
    };
    let facts = prompt::cover_facts(&state.db, user.user_id, user.is_admin(), id).await?;
    let draft = prompt::draft(&facts, language);
    let request = &refine(&draft, language);
    let ask = |model| async move {
        match model {
            Model::Text(model) => complete_json::<Refined>(model.as_ref(), request).await,
            Model::Image(_) => Err(AiError::InvalidOutput),
        }
    };
    let today = usage::today();
    let refined = match call(&state, &user, Function::CoverPrompt, &today, ask).await {
        Ok((refined, _)) => refined.prompt.trim().chars().take(PROMPT_MAX).collect(),
        // No text model for the prompt: the draft as it is.
        Err(e) if e.code == "ai_unavailable" => String::new(),
        Err(e) => return Err(e),
    };
    Ok(Json(if refined.is_empty() {
        CoverPrompt {
            prompt: draft,
            refined: false,
        }
    } else {
        CoverPrompt {
            prompt: refined,
            refined: true,
        }
    }))
}

/// The prompt of a generated cover, as the user left it.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = CoverGenerate)]
#[serde(deny_unknown_fields)]
pub(crate) struct Generate {
    /// 1 to 2000 characters, without the fixed rules: the server adds them.
    description: String,
}

/// Save a generated image in the playlist history without changing the active cover.
/// The image model receives the description followed by the fixed rules.
#[utoipa::path(
    post,
    path = "/api/playlists/{id}/covers/generate",
    operation_id = "playlists_cover_generate",
    tag = "playlists",
    params(("id" = i64, Path)),
    request_body = Generate,
    responses(
        (status = 201, description = "Saved", body = CoverImage),
        (status = 403, description = "Missing permission"),
        (status = 409, description = "Image model unavailable"),
        (status = 422, description = "Invalid description"),
        (status = 429, description = "A daily limit of the AI is reached"),
        (status = 502, description = "The provider failed, or its image is not usable"),
    )
)]
pub(crate) async fn generate(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<Generate>,
) -> Result<(StatusCode, Json<CoverImage>), ApiError> {
    // Before the call: a refused request costs no call of the day.
    playlists::can_change(&state.db, user.user_id, user.is_admin(), id).await?;
    let request = &ImageRequest {
        prompt: prompt::full_prompt(&body.description)?,
        timeout: IMAGE_TIMEOUT,
    };
    let ask = |model| async move {
        let Model::Image(model) = model else {
            return Err(AiError::InvalidOutput);
        };
        let image = model.generate(request).await?;
        // Checked inside the call, so the log line tells an image melodico cannot use.
        tokio::task::spawn_blocking(move || generated(&image.bytes))
            .await
            .map_err(|_| AiError::InvalidOutput)?
            .map_err(|_| AiError::InvalidOutput)
    };
    let today = usage::today();
    let (jpeg, assignment) = call(&state, &user, Function::CoverImage, &today, ask).await?;
    let dir = state.data_dir.join(crate::images::COVERS_DIR);
    let cover = tokio::task::spawn_blocking(move || save(&dir, &jpeg))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)?;
    let image = playlists::covers::add(
        &state.db,
        user.user_id,
        user.is_admin(),
        id,
        &playlists::covers::NewCover {
            source: "ai",
            file: &cover,
            description: Some(body.description.trim()),
            prompt: Some(&request.prompt),
            provider: Some(assignment.provider.as_str()),
            model: Some(&assignment.model),
            original_name: None,
        },
    )
    .await?;
    Ok((StatusCode::CREATED, Json(image)))
}

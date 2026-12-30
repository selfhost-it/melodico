//! `GET /api/server/info`: what the UI needs to know about the server. Everyone gets what the
//! sign-in page needs, the version included; a signed-in user also gets the features
//! that are on, and an admin what `melodico.toml` sets and how the folders are.

pub(crate) mod admin;

use axum::extract::{Query, State};
use axum::{Extension, Json};
use melodico_core::ai::Function;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// What the UI needs to know about the server.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ServerInfo {
    /// The version of melodico, shown on the sign-in page.
    version: &'static str,
    /// False without HTTPS: the UI shows a banner.
    secure_context: bool,
    /// The OIDC provider, if configured: the sign-in page offers it by its name.
    oidc: Option<OidcProvider>,
    /// False without ffmpeg and its encoders: tracks play as their original files, and the UI
    /// tells the admin.
    transcoding: bool,
    /// `public_url` without its final slash, where users and apps reach melodico; null without it.
    public_url: Option<String>,
    /// The optional features that are on; null before sign-in.
    features: Option<Features>,
    /// True while the setup code waits for the first admin: the sign-in page opens the setup.
    needs_setup: bool,
    /// For an admin; null for everyone else.
    admin: Option<admin::AdminInfo>,
}

/// The optional features that are on: the UI shows what they add only then.
#[derive(Serialize, utoipa::ToSchema)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one independent switch per feature, as the JSON of the API"
)]
pub(crate) struct Features {
    /// An audiobook directory is configured. The user still needs library access.
    audiobooks: bool,
    /// Deezer is on (the setting `deezer.enabled`).
    deezer: bool,
    /// Open Library is on (the setting `openlibrary.enabled`).
    openlibrary: bool,
    /// The radio catalog has stations.
    radio: bool,
    /// An AI provider is configured and its costs are accepted.
    ai: bool,
    /// The function `cover_image` has a provider, configured and with its costs accepted:
    /// "Genera copertina" can work.
    ai_cover: bool,
    /// Whether starting playback should request lyrics.
    lyrics_auto: bool,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct InfoQuery {
    /// `true`: an admin also gets `admin.data_used`, which walks every file of `data_dir`. Only the
    /// settings page asks: the app shell reads this endpoint on every page.
    #[serde(default)]
    data_used: bool,
    /// Ask for the state and error of this restore job (admins only).
    restore_job_id: Option<i64>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct OidcProvider {
    display_name: String,
}

/// What the UI needs to know about the server: the sign-in page for everyone, more once signed in.
#[utoipa::path(
    get,
    path = "/api/server/info",
    operation_id = "server_info",
    tag = "server",
    params(InfoQuery),
    responses((status = 200, description = "OK", body = ServerInfo))
)]
pub(crate) async fn server_info(
    State(state): State<AppState>,
    user: Option<Extension<CurrentUser>>,
    Query(query): Query<InfoQuery>,
) -> Result<Json<ServerInfo>, ApiError> {
    let oidc = state.oidc.display_name().map(|name| OidcProvider {
        display_name: name.to_owned(),
    });
    let features = match user {
        Some(_) => Some(Features {
            audiobooks: state.audiobooks_dir.is_some(),
            deezer: melodico_providers::deezer::enabled(&state.db).await,
            openlibrary: melodico_providers::openlibrary::enabled(&state.db).await,
            radio: melodico_core::radio::has_stations(&state.db)
                .await
                .map_err(ApiError::internal)?,
            lyrics_auto: crate::settings::lyrics_mode(&state.db).await?
                == crate::settings::LyricsMode::Automatic,
            ai: crate::ai::admin::any_usable(&state).await?,
            ai_cover: crate::ai::admin::function_usable(&state, Function::CoverImage).await?,
        }),
        None => None,
    };
    let admin = match &user {
        Some(Extension(user)) if user.is_admin() => Some(admin::info(&state, query).await?),
        _ => None,
    };
    Ok(Json(ServerInfo {
        version: env!("CARGO_PKG_VERSION"),
        secure_context: state.site.secure_context(),
        oidc,
        transcoding: state.transcoder.is_some(),
        public_url: state
            .site
            .public_url
            .as_ref()
            .map(|url| url.as_str().trim_end_matches('/').to_owned()),
        features,
        needs_setup: state.setup.needed(),
        admin,
    }))
}

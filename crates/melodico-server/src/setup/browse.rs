//! The subfolders of the folders of the configuration, for the setup: `POST /api/setup/folders`. Before
//! there is an admin the setup code stands for a session, and the answer holds names of folders only: no
//! files, no sizes, nothing outside the folders of the configuration. See docs/auth.md, "First start".

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use super::verify;
use crate::AppState;
use crate::client::ClientIp;
use crate::error::ApiError;
use crate::library::folders::{Kind, no_folder, read, resolve};

/// The most folders an answer names.
const MOST: usize = 500;

/// A folder of the configuration.
#[derive(Clone, Copy, Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SetupRoot {
    /// `music_dir`.
    Music,
    /// `audiobooks_dir`.
    Audiobooks,
}

/// The folder to browse, with the setup code.
#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct SetupBrowse {
    code: String,
    root: SetupRoot,
    /// Relative to the folder `root`, `/` between names; empty for the folder itself.
    path: String,
}

/// The subfolders of a folder.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub(crate) struct SetupSubfolders {
    /// Their names, in order. Hidden ones are left out, and so are links that leave the folder of the
    /// configuration.
    folders: Vec<String>,
    /// True when there are more than the 500 of `folders`.
    more: bool,
}

/// `POST /api/setup/folders`: the subfolders of a folder of the configuration, while the setup code
/// waits for the first admin. The code is checked as `POST /api/setup/check` does, with the same limits
/// and errors. A path that leaves the folder of the configuration is 400 `invalid_path`, a folder that
/// is not there 404 `not_found`, one the server cannot read 422 `folder_unreadable`.
#[utoipa::path(
    post,
    path = "/api/setup/folders",
    operation_id = "setup_folders",
    tag = "auth",
    request_body = SetupBrowse,
    responses((status = 200, description = "OK", body = SetupSubfolders))
)]
pub(crate) async fn browse(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(body): Json<SetupBrowse>,
) -> Result<Response, ApiError> {
    if let Err(refused) = verify(&state.setup, ip, &body.code).await {
        return Ok(refused);
    }
    let root = match body.root {
        SetupRoot::Music => state.music_dir,
        SetupRoot::Audiobooks => state.audiobooks_dir,
    }
    .ok_or_else(no_folder)?;
    // The disk may be a slow share.
    let listed = tokio::task::spawn_blocking(move || {
        let (dir, root) = resolve(&root, &body.path)?;
        read(&dir, &root).map_err(|e| {
            tracing::warn!(error = %e, "setup: a folder cannot be read");
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "folder_unreadable",
                "the server cannot read the folder",
            )
        })
    })
    .await
    .map_err(ApiError::internal)??;
    let mut folders: Vec<String> = listed
        .into_iter()
        .filter(|entry| entry.1 == Kind::Folder)
        .map(|entry| entry.0)
        .collect();
    let more = folders.len() > MOST;
    folders.truncate(MOST);
    Ok(Json(SetupSubfolders { folders, more }).into_response())
}

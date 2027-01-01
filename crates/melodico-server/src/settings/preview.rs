//! Non-writing estimates for the categories that are actually moving to a folder.
use axum::{
    Json,
    extract::State,
    http::{StatusCode, header::CACHE_CONTROL},
    response::{IntoResponse, Response},
};
use melodico_core::{
    access::Library,
    settings::storage::{Category, Destination},
};
use melodico_scanner::transfer::{self, Estimate};

use super::{object::Object, storage::StorageChange};
use crate::{
    AppState,
    auth::{CurrentUser, RequireAdmin, Requirement},
    error::ApiError,
};

impl StorageChange {
    pub(super) fn allowed(&self, user: &CurrentUser) -> Result<(), ApiError> {
        if self.music.is_some() {
            Requirement::AdminIn(Library::Music).check(Some(user))?;
        }
        if self.audiobooks.is_some() {
            Requirement::AdminIn(Library::Audiobooks).check(Some(user))?;
        }
        Ok(())
    }

    pub(super) async fn moving(&self, state: &AppState) -> Result<Vec<Category>, ApiError> {
        let changes = self
            .values(state)
            .map_err(|e| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", e))?;
        let mut tx = state.db.read().begin().await.map_err(ApiError::internal)?;
        let mut moving = Vec::new();
        for category in [
            Category::MusicMetadata,
            Category::MusicCovers,
            Category::MusicLyrics,
            Category::ArtistMetadata,
            Category::ArtistPhotos,
            Category::AudiobookMetadata,
            Category::AudiobookCovers,
        ] {
            if changes.contains(&category.setting(Destination::Album))
                && category.read(&mut tx).await.map_err(ApiError::internal)? == Destination::Data
            {
                moving.push(category);
            }
        }
        tx.commit().await.map_err(ApiError::internal)?;
        Ok(moving)
    }
}

#[utoipa::path(post,path="/api/admin/library/transfer/preview",operation_id="admin_transfer_preview",tag="admin",
 request_body=StorageChange,responses((status=200,description="Local files and additional bytes by category",body=[Estimate])))]
pub(crate) async fn count(
    RequireAdmin(user): RequireAdmin,
    State(state): State<AppState>,
    Json(Object(change)): Json<Object<StorageChange>>,
) -> Result<Response, ApiError> {
    change.allowed(&user)?;
    let categories = change.moving(&state).await?;
    let (books, music): (Vec<_>, Vec<_>) = categories
        .into_iter()
        .partition(|c| matches!(c, Category::AudiobookMetadata | Category::AudiobookCovers));
    let mut report = vec![];
    for (root, group) in [
        (state.music_dir.as_deref(), music),
        (state.audiobooks_dir.as_deref(), books),
    ] {
        if let Some(root) = root
            && !group.is_empty()
        {
            report.extend(
                transfer::preview(&state.db, root, &state.data_dir, &group)
                    .await
                    .map_err(ApiError::internal)?,
            );
        }
    }
    Ok(([(CACHE_CONTROL, "no-store")], Json(report)).into_response())
}

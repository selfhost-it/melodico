//! Refresh write diagnostics and retry queued saves after a permission recheck.
use std::path::Path;

use melodico_core::config::media::MediaRoot;
use melodico_scanner::{book_sync, job::retry_music, lyrics, sync::recovery};

use crate::{AppState, error::ApiError};

pub(super) async fn known(state: &AppState, library: MediaRoot) -> Result<(), ApiError> {
    if library == MediaRoot::Audiobooks {
        let failures = book_sync::failures(&state.db)
            .await
            .map_err(ApiError::internal)?;
        return state
            .media_access
            .persisted(library, failures)
            .await
            .map_err(ApiError::internal);
    }
    let mut failures = recovery::failures(&state.db)
        .await
        .map_err(ApiError::internal)?;
    for item in super::transfer::failures(&state.db)
        .await
        .map_err(ApiError::internal)?
    {
        if !item.conflict {
            failures.push((item.album_id, item.folder, item.reason));
        }
    }
    for item in lyrics::issues(&state.db)
        .await
        .map_err(ApiError::internal)?
    {
        if let Some(reason) = item.failure {
            failures.push((item.album, item.folder, reason));
        }
    }
    state
        .media_access
        .persisted(MediaRoot::Music, failures)
        .await
        .map_err(ApiError::internal)
}

pub(super) async fn recheck(
    state: &AppState,
    library: MediaRoot,
    root: &Path,
) -> Result<(), ApiError> {
    let verified = state.media_access.take_verified(library);
    if library == MediaRoot::Audiobooks {
        for (id, path) in verified {
            book_sync::clear_access_error(&state.db, id, &path)
                .await
                .map_err(ApiError::internal)?;
        }
        book_sync::retry(&state.db, root, &state.data_dir, || false)
            .await
            .map_err(ApiError::internal)?;
        return known(state, library).await;
    }
    for (album, path) in verified {
        recovery::clear_access_error(&state.db, album, &path)
            .await
            .map_err(ApiError::internal)?;
    }
    retry_music(&state.db, root, &state.data_dir, || false)
        .await
        .map_err(ApiError::internal)?;
    known(state, library).await
}

pub(super) async fn saves(
    state: &AppState,
    library: MediaRoot,
) -> Result<super::transfer::Saves, ApiError> {
    match library {
        MediaRoot::Music => super::transfer::saves(&state.db).await,
        MediaRoot::Audiobooks => book_sync::saves(&state.db).await,
    }
    .map_err(ApiError::internal)
}

//! Web clients report visits explicitly. Ordinary GET requests can be prefetches.
use crate::AppState;
use axum::{
    extract::{Path, State},
    http::StatusCode,
};

#[utoipa::path(post,path="/api/albums/{id}/opened",operation_id="album_opened",tag="library",
params(("id"=i64,Path)),responses((status=204,description="Album access reported")))]
pub(crate) async fn opened(State(state): State<AppState>, Path(id): Path<i64>) -> StatusCode {
    if let Some(root) = &state.music_dir
        && melodico_scanner::sync::upgrade::opened(&state.db, root, id)
            .await
            .is_err()
    {
        tracing::warn!(album = id, "could not check album document version");
    }
    StatusCode::NO_CONTENT
}

#[utoipa::path(post,path="/api/tracks/{id}/started",operation_id="track_started",tag="library",
params(("id"=i64,Path)),responses((status=204,description="Playback start reported")))]
pub(crate) async fn started(State(state): State<AppState>, Path(id): Path<i64>) -> StatusCode {
    if let Some(root) = &state.music_dir
        && melodico_scanner::sync::upgrade::playing(&state.db, root, id)
            .await
            .is_err()
    {
        tracing::warn!(track = id, "could not check playing album document version");
    }
    StatusCode::NO_CONTENT
}

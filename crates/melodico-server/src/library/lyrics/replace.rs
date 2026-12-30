//! A fresh search returns an expiring proposal. Nothing enters the shared cache
//! or the collection until the same administrator confirms that exact result.
use super::{Line, Lyrics, LyricsSource, LyricsStatus, files, provider_lines, read};
use crate::{
    AppState,
    auth::CurrentUser,
    error::ApiError,
    settings::{self, LyricsOptions},
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use melodico_core::{
    library::{
        Error,
        lyrics::{self, ResultKind, Source},
    },
    settings::storage::Destination,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Previews(HashMap<i64, Proposal>);

struct Proposal {
    expires: Instant,
    id: i64,
    token: String,
    options: LyricsOptions,
    before: Source,
    revision: Option<String>,
    encoded: String,
}

#[derive(Serialize, utoipa::ToSchema)]
#[schema(as=LyricsPreview)]
pub(crate) struct Preview {
    token: String,
    lines: Vec<Line>,
    storage: Destination,
    replaces_file: bool,
}

fn stale() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "lyrics_changed",
        "Check the current lyrics and search again",
    )
}

fn unchanged(before: &Source, now: &Source) -> bool {
    before.fingerprint == now.fingerprint
        && before.path == now.path
        && before.preferred_path == now.preferred_path
        && before.updated_at == now.updated_at
        && before.album_id == now.album_id
        && before.body == now.body
}

#[utoipa::path(
    post, path = "/api/tracks/{id}/lyrics/preview", operation_id = "tracks_lyrics_preview", tag = "library",
    params(("id" = i64, Path)),
    responses((status = 200, body = Preview), (status = 403, description = "Music administrator required"),
        (status = 404, description = "No replacement lyrics"), (status=409,description="Lyrics or settings changed"),
        (status=503,description="Lookup unavailable"))
)]
pub(crate) async fn preview(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Preview>, ApiError> {
    let mut pending = state.lyrics.fetch.lock().await;
    pending.0.retain(|_, p| p.expires > Instant::now());
    pending.0.remove(&user.user_id);
    let options = settings::lyrics(&state.db).await?;
    let (before, old) = read(&state.lyrics, id, options.mode).await?;
    if !old.can_search {
        return Err(stale());
    }
    let record = state
        .lyrics
        .lrclib
        .lookup(
            before.artist.as_deref().unwrap_or_default(),
            before.title.as_deref().unwrap_or_default(),
            before.album.as_deref(),
            (before.duration_ms + 500) / 1000,
        )
        .await
        .map_err(|_| {
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "lyrics_unavailable",
                "Lookup unavailable",
            )
        })?;
    let lines = record
        .filter(|r| !r.instrumental)
        .and_then(provider_lines)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "lyrics_missing",
                "No replacement lyrics",
            )
        })?;
    let (now, current) = read(&state.lyrics, id, options.mode).await?;
    if settings::lyrics(&state.db).await? != options
        || !unchanged(&before, &now)
        || current.revision != old.revision
        || !current.can_search
    {
        return Err(stale());
    }
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).map_err(ApiError::internal)?;
    let token = format!("{:032x}", u128::from_be_bytes(nonce));
    let ext = if lines[0].start.is_some() {
        "lrc:"
    } else {
        "txt:"
    };
    let replaces_file = options.storage == Destination::Album
        && old.revision.as_deref().is_some_and(|s| s.starts_with(ext));
    pending.0.insert(
        user.user_id,
        Proposal {
            expires: Instant::now() + Duration::from_secs(600),
            id,
            token: token.clone(),
            options,
            before,
            revision: old.revision,
            encoded: serde_json::to_string(&lines).map_err(ApiError::internal)?,
        },
    );
    Ok(Json(Preview {
        token,
        lines,
        storage: options.storage,
        replaces_file,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as=LyricsConfirmation)]
pub(crate) struct Confirmation {
    token: String,
    replace_without_backup: bool,
}

#[utoipa::path(
    post, path = "/api/tracks/{id}/lyrics/confirm", operation_id = "tracks_lyrics_confirm", tag = "library",
    params(("id" = i64, Path)), request_body = Confirmation,
    responses((status = 200, body = Lyrics), (status = 403, description = "Music administrator required"),
        (status=409,description="Lyrics or settings changed"))
)]
pub(crate) async fn confirm(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<Confirmation>,
) -> Result<Json<Lyrics>, ApiError> {
    let mut pending = state.lyrics.fetch.lock().await;
    let proposal = pending.0.remove(&user.user_id).ok_or_else(stale)?;
    if !body.replace_without_backup
        || proposal.id != id
        || proposal.token != body.token
        || proposal.expires <= Instant::now()
    {
        return Err(stale());
    }
    let _album = melodico_scanner::sync::lock(proposal.before.album_id).await;
    let options = settings::lyrics(&state.db).await?;
    let (item, current) = read(&state.lyrics, id, options.mode).await?;
    if options != proposal.options
        || !current.can_search
        || !unchanged(&proposal.before, &item)
        || current.revision != proposal.revision
        || current.source == Some(LyricsSource::Embedded)
        || current.status != LyricsStatus::Found
    {
        return Err(stale());
    }
    let folder = options.storage == Destination::Album;
    if !lyrics::store(
        &state.db,
        id,
        &item,
        ResultKind::Found(&proposal.encoded),
        folder,
        proposal.revision.as_deref(),
    )
    .await?
    {
        return Err(stale());
    }
    if folder {
        let root = state.music_dir.as_deref().ok_or(Error::NotFound)?;
        files::flush(&state.db, root, id)
            .await
            .map_err(ApiError::internal)?;
    }
    Ok(Json(super::offline(&state, id, options.mode).await?))
}

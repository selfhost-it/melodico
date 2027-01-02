//! Step 3 of the import: each file of the album of the library matched with a track of the
//! Deezer album chosen in step 1. Nothing is saved but the Deezer archive: the user changes the
//! matches in the browser, and the import sends them. See docs/deezer.md.

use std::path::Path as FilePath;

use axum::Json;
use axum::extract::{Path, State};
use melodico_core::library::albums::AlbumFile;
use melodico_providers::deezer::matching::{self, File, Method};
use serde::{Deserialize, Serialize};

use super::preview::not_found;
use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The request of the matches.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = DeezerMatchRequest)]
pub(crate) struct MatchRequest {
    /// The Deezer album chosen in step 1.
    deezer_album_id: u64,
}

/// A row of the table "Tuo file | Brano di Deezer | Come".
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerFileMatch)]
pub(crate) struct FileMatch {
    /// The id of the track of the library.
    track_id: i64,
    /// "Tuo file": the name of the file, without its folder.
    name: String,
    /// Seconds.
    duration: u32,
    /// The track of Deezer found; null for none.
    deezer_track_id: Option<u64>,
    /// "Come".
    method: Method,
}

/// A track of the Deezer album, for the choice of the user.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerAlbumTrack)]
pub(crate) struct DeezerTrack {
    id: u64,
    title: String,
    /// Seconds.
    duration: u32,
    disc: u32,
    position: u32,
}

/// The matches of step 3.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerMatching)]
pub(crate) struct Matching {
    /// Opaque revision of the album files and the selected Deezer edition.
    revision: String,
    deezer_album_id: u64,
    /// The files of the album, in the order of its page.
    files: Vec<FileMatch>,
    /// The tracks of the Deezer album, in its order.
    tracks: Vec<DeezerTrack>,
}

/// `POST /api/albums/{id}/deezer/match`: the track of the Deezer album that each file of the album
/// `id` matches, found by title, by name or by duration. The Deezer album is read from the archive,
/// or downloaded into it.
#[utoipa::path(
    post,
    path = "/api/albums/{id}/deezer/match",
    operation_id = "deezer_match",
    tag = "library",
    params(("id" = i64, Path)),
    request_body = MatchRequest,
    responses((status = 200, description = "OK", body = Matching),
              (status = 409, description = "Resolve the album metadata conflict first"))
)]
pub(crate) async fn matches(
    _user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<MatchRequest>,
) -> Result<Json<Matching>, ApiError> {
    let comparison = super::comparison(&state, id, request.deezer_album_id).await?;
    let files = comparison.files;
    let (_, tracks) = state
        .deezer
        .album(request.deezer_album_id)
        .await
        .map_err(not_found)?;
    let local: Vec<File> = files.iter().map(file).collect();
    let found = matching::matches(&local, &tracks);
    Ok(Json(Matching {
        revision: comparison.revision,
        deezer_album_id: request.deezer_album_id,
        files: files
            .into_iter()
            .zip(local)
            .zip(found)
            .map(|((f, local), found)| FileMatch {
                track_id: f.id,
                name: local.name,
                duration: local.duration,
                deezer_track_id: found.track.map(|t| tracks[t].id),
                method: found.method,
            })
            .collect(),
        tracks: tracks
            .iter()
            .map(|t| DeezerTrack {
                id: t.id,
                title: t.title.clone(),
                duration: t.duration,
                disc: t.disk_number,
                position: t.track_position,
            })
            .collect(),
    }))
}

/// What the engine knows of a file.
pub(super) fn file(f: &AlbumFile) -> File {
    let name = FilePath::new(&f.path)
        .file_name()
        .map_or_else(|| f.path.clone(), |n| n.to_string_lossy().into_owned());
    File {
        title: f.title.clone(),
        name,
        disc: u32::try_from(f.disc).unwrap_or(1),
        number: f.number.and_then(|n| u32::try_from(n).ok()),
        duration: u32::try_from((f.duration_ms + 500) / 1000).unwrap_or(0),
    }
}

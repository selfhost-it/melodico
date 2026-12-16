//! The folders of the music folder: the Folders page lists a folder as the disk has it,
//! with what the library knows of each entry. A request never leaves the music folder: a path with
//! `..` or absolute is refused, so is a folder whose real path, links resolved, is outside, and an
//! entry that is a link to outside is not listed.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use melodico_core::library::folders::{self, AlbumLink, FileTags, FolderStats};
use melodico_scanner::walk::EXTENSIONS;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::error::ApiError;

/// The request of a folder.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct FolderQuery {
    /// Relative to the music folder, `/` between names; empty or absent for the music folder.
    #[serde(default)]
    path: String,
}

/// What an entry of a folder is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = EntryKind)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Folder,
    /// A file with the extension of an audio file the scan reads.
    Audio,
    Other,
}

/// An entry of a folder.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = FolderEntry)]
pub(crate) struct Entry {
    name: String,
    kind: Kind,
    /// Bytes: of the file, or of the tracks of the library below the folder.
    size: i64,
    /// The tracks of the library: 1 for the audio file of a track, those below a folder.
    tracks: i64,
    /// Milliseconds: of the track of the file, or of the tracks below the folder; 0 for another.
    duration_ms: i64,
    /// Unix seconds.
    modified: Option<i64>,
    /// The album the folder is.
    album_id: Option<i64>,
    /// The track the audio file is.
    track_id: Option<i64>,
    /// "Senza tag": the file has no title tag, or a track below the folder has none.
    untagged: bool,
    /// The tags the scan read from the audio file of a track.
    tags: Option<FileTags>,
}

/// A folder of the music folder.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub(crate) struct Folder {
    /// Relative to the music folder; empty for the music folder.
    path: String,
    /// The album the folder is.
    album: Option<AlbumLink>,
    /// The subfolders, then the files, by name. Hidden names are left out.
    entries: Vec<Entry>,
}

fn invalid_path() -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        "invalid_path",
        "the path leaves the music folder",
    )
}

pub(crate) fn no_folder() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such folder")
}

/// The real path of the folder `path` of the music folder `root`, and the real path of `root`.
pub(crate) fn resolve(root: &Path, path: &str) -> Result<(PathBuf, PathBuf), ApiError> {
    // Split by hand: `Path::components` drops `.` and empty names, which would let `a/./b` and
    // `a//b` through while the lookups in the library compare the path as given.
    if !path.is_empty() && path.split('/').any(|name| matches!(name, "" | "." | "..")) {
        return Err(invalid_path());
    }
    let relative = Path::new(path);
    let root = root.canonicalize().map_err(|_| no_folder())?;
    let real = root
        .join(relative)
        .canonicalize()
        .map_err(|_| no_folder())?;
    if !real.starts_with(&root) {
        return Err(invalid_path());
    }
    if !real.is_dir() {
        return Err(no_folder());
    }
    Ok((real, root))
}

/// An entry on the disk: name, kind, bytes and time.
pub(crate) type Listed = (String, Kind, i64, Option<i64>);

/// The entries of the folder `dir` that stay in `root`, hidden names left out, with their size and
/// time on the disk.
pub(crate) fn read(dir: &Path, root: &Path) -> std::io::Result<Vec<Listed>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if entry.file_type()?.is_symlink()
            && !fs::canonicalize(&path).is_ok_and(|real| real.starts_with(root))
        {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .and_then(|d| i64::try_from(d.as_secs()).ok());
        let audio = Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
        let (kind, size) = match (meta.is_dir(), audio) {
            (true, _) => (Kind::Folder, 0),
            (false, true) => (Kind::Audio, i64::try_from(meta.len()).unwrap_or(i64::MAX)),
            (false, false) => (Kind::Other, i64::try_from(meta.len()).unwrap_or(i64::MAX)),
        };
        entries.push((name, kind, size, modified));
    }
    entries.sort_by(|a, b| {
        (a.1 != Kind::Folder, a.0.to_lowercase()).cmp(&(b.1 != Kind::Folder, b.0.to_lowercase()))
    });
    Ok(entries)
}

/// `GET /api/folders?path=`: a folder of the music folder, for the Folders page.
#[utoipa::path(
    get,
    path = "/api/folders",
    operation_id = "folders_show",
    tag = "library",
    params(FolderQuery),
    responses((status = 200, description = "OK", body = Folder))
)]
pub(crate) async fn show(
    State(state): State<AppState>,
    Query(query): Query<FolderQuery>,
) -> Result<Json<Folder>, ApiError> {
    let root = state.music_dir.clone().ok_or_else(no_folder)?;
    let path = query.path.trim_end_matches('/').to_owned();
    let (dir, root) = resolve(&root, &path)?;
    let entries = tokio::task::spawn_blocking(move || read(&dir, &root))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)?;
    let full = |name: &str| {
        if path.is_empty() {
            name.to_owned()
        } else {
            format!("{path}/{name}")
        }
    };
    let files: Vec<String> = entries
        .iter()
        .filter(|e| e.1 == Kind::Audio)
        .map(|e| full(&e.0))
        .collect();
    let mut known = folders::known(&state.db, &path, &files).await?;
    let entries = entries
        .into_iter()
        .map(|(name, kind, size, modified)| {
            let folder = match kind {
                Kind::Folder => known.folders.remove(&name).unwrap_or_default(),
                _ => FolderStats::default(),
            };
            let track = known.tracks.remove(&full(&name));
            let untagged = folder.untagged || track.as_ref().is_some_and(|t| t.untagged);
            Entry {
                name,
                kind,
                size: if kind == Kind::Folder {
                    folder.size
                } else {
                    size
                },
                modified,
                tracks: if kind == Kind::Folder {
                    folder.tracks
                } else {
                    i64::from(track.is_some())
                },
                duration_ms: track.as_ref().map_or(folder.duration_ms, |t| t.duration_ms),
                album_id: folder.album_id,
                track_id: track.as_ref().map(|t| t.id),
                untagged,
                tags: track.map(|t| t.tags),
            }
        })
        .collect();
    Ok(Json(Folder {
        path,
        album: known.album,
        entries,
    }))
}

#[cfg(test)]
mod tests;

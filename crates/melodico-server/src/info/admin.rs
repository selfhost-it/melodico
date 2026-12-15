//! What only an admin sees of the server: the values of `melodico.toml`, which the UI shows read-only,
//! the state of the folders and of the file watcher, the space used and the last backup and export.

use std::io::ErrorKind;
use std::path::Path;

use melodico_core::jobs;
use melodico_scanner::watch;
use serde::Serialize;

use crate::AppState;
use crate::error::ApiError;

/// The server as an admin sees it.
#[derive(Serialize, utoipa::ToSchema)]
#[schema(as = ServerAdminInfo)]
pub(crate) struct AdminInfo {
    /// `music_dir`, null when it is not configured.
    music_dir: Option<Folder>,
    /// `audiobooks_dir`, null when it is not configured.
    audiobooks_dir: Option<Folder>,
    data_dir: Folder,
    /// The bytes of the files in `data_dir`; null unless asked with `data_used=true`, as it walks
    /// every file of the caches.
    data_used: Option<u64>,
    /// What the file watcher does now; null without `music_dir`.
    watcher: Option<watch::State>,
    /// `ffmpeg_path`.
    ffmpeg_path: String,
    /// The encoders of the transcodes, once ffmpeg has them; empty when transcoding is off.
    encoders: Vec<&'static str>,
    /// `metrics.listen` when `metrics.enabled`; else null.
    metrics: Option<String>,
    /// When the last backup ended well, in seconds since 1970; null before the first.
    last_backup: Option<i64>,
    /// When the last export ended well, in seconds since 1970; null before the first.
    last_export: Option<i64>,
}

/// A folder of the configuration.
#[derive(Serialize, utoipa::ToSchema)]
#[schema(as = ServerFolder)]
pub(crate) struct Folder {
    path: String,
    state: FolderState,
}

#[derive(Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FolderState {
    Readable,
    // Readable, with nothing in it: a network share that is not mounted, or a Docker volume that
    // points at the wrong folder.
    Empty,
    NotFound,
    Unreadable,
}

pub(super) async fn info(state: &AppState, data_used: bool) -> Result<AdminInfo, ApiError> {
    let last_backup = jobs::last_done(&state.db, "backup")
        .await
        .map_err(ApiError::internal)?;
    let last_export = jobs::last_done(&state.db, "export")
        .await
        .map_err(ApiError::internal)?;
    let (music, audiobooks, data) = (
        state.music_dir.clone(),
        state.audiobooks_dir.clone(),
        state.data_dir.clone(),
    );
    // The walk of data_dir reads every file of the caches.
    let (music_dir, audiobooks_dir, data_dir, data_used) = tokio::task::spawn_blocking(move || {
        (
            music.as_deref().map(folder),
            audiobooks.as_deref().map(folder),
            folder(&data),
            data_used.then(|| used(&data)),
        )
    })
    .await
    .map_err(ApiError::internal)?;
    Ok(AdminInfo {
        music_dir,
        audiobooks_dir,
        data_dir,
        data_used,
        watcher: state.music_dir.is_some().then(|| state.watcher.get()),
        ffmpeg_path: state.ffmpeg_path.display().to_string(),
        encoders: if state.transcoder.is_some() {
            melodico_media::transcode::ENCODERS.to_vec()
        } else {
            Vec::new()
        },
        metrics: state.metrics.map(|address| address.to_string()),
        last_backup,
        last_export,
    })
}

/// `path`, whether melodico can list it and whether it holds anything.
pub(crate) fn folder(path: &Path) -> Folder {
    let state = match std::fs::read_dir(path) {
        Ok(mut entries) => match entries.next() {
            None => FolderState::Empty,
            Some(Ok(_)) => FolderState::Readable,
            // EIO or ESTALE on the first entry: a broken share melodico cannot list.
            Some(Err(_)) => FolderState::Unreadable,
        },
        Err(e) if e.kind() == ErrorKind::NotFound => FolderState::NotFound,
        Err(_) => FolderState::Unreadable,
    };
    Folder {
        path: path.display().to_string(),
        state,
    }
}

/// The bytes of the files under `dir`, without following links; what cannot be read counts 0.
fn used(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => used(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}

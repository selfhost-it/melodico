//! Non-writing root checks and explicit, library-scoped probes for administrators.

mod pending;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use axum::response::Response;
use melodico_core::access::Library;
use melodico_core::config::media::{
    MediaRoot, Preliminary, Reason, RootAccess, WriteFailures, probe,
};
use serde::{Deserialize, Serialize};
use tokio::task::spawn_blocking;

use super::health::report;
use crate::AppState;
use crate::auth::{RequireAdmin, Requirement};
use crate::error::ApiError;
pub use pending::AccessChecks;

#[derive(Clone, Copy, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = MediaCheckAction)]
pub(super) enum Action {
    /// An administrator explicitly selected folder storage.
    Select,
    /// Also test known failed subfolders.
    Recheck,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct MediaCheck {
    action: Action,
}

#[derive(Clone, Copy, Serialize, utoipa::ToSchema)]
struct MediaProbe {
    /// Unix seconds at completion of the root probe.
    checked_at: i64,
    writable: bool,
    #[schema(required = true)]
    failure: Option<probe::Failure>,
    /// Number of additional folders checked, excluding the root.
    folders_checked: usize,
}

#[derive(Serialize, utoipa::ToSchema)]
struct MediaProblem {
    /// Album or audiobook in this library.
    work_id: i64,
    /// Relative to the selected library root.
    folder: String,
    reason: Reason,
    /// Failed step of an explicit check, null for a reported save error.
    #[schema(required = true)]
    stage: Option<probe::Stage>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct MediaAccess {
    /// Current effective access to the configured root only.
    preliminary: Preliminary,
    /// Last explicit check in this process, null until requested.
    #[schema(required = true)]
    last_probe: Option<MediaProbe>,
    /// The root allows writes but specific folders have known access problems.
    partial: bool,
    affected_works: usize,
    problems: Vec<MediaProblem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    saves: Option<super::transfer::Saves>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retried: Option<super::transfer::Saves>,
}

fn library(root: MediaRoot) -> Library {
    match root {
        MediaRoot::Music => Library::Music,
        MediaRoot::Audiobooks => Library::Audiobooks,
    }
}

fn configured(state: &AppState, root: MediaRoot) -> Option<PathBuf> {
    match root {
        MediaRoot::Music => state.music_dir.clone(),
        MediaRoot::Audiobooks => state.audiobooks_dir.clone(),
    }
}

async fn inspect(
    state: &AppState,
    root: MediaRoot,
    action: Option<Action>,
) -> Result<MediaAccess, ApiError> {
    super::retry::known(state, root).await?;
    let path = configured(state, root);
    run(state.media_access.clone(), root, action, move |known| {
        let preliminary = root.preliminary_at(path.as_deref());
        let probe = action.zip(path).map(|(action, path)| {
            let request = match action {
                Action::Select => probe::Request::Select,
                Action::Recheck => probe::Request::Recheck(known),
            };
            probe::check(&path, request)
        });
        (preliminary, probe)
    })
    .await
}

/// Once dispatched, the worker owns the permit and records its result even
/// when the client disconnects or an HTTP timeout drops the awaiting future.
async fn run(
    access: Arc<AccessChecks>,
    root: MediaRoot,
    action: Option<Action>,
    work: impl FnOnce(&WriteFailures) -> (Preliminary, Option<probe::Report>) + Send + 'static,
) -> Result<MediaAccess, ApiError> {
    let permit = access.for_root(root).gate.clone().lock_owned().await;
    spawn_blocking(move || {
        let _permit = permit;
        let checks = access.for_root(root);
        let known = checks.history().targets(action);
        let (preliminary, probe) = work(&known);
        let mut history = checks.history();
        if let Some(probe) = probe {
            history.last_probe = Some(MediaProbe {
                checked_at: probe.checked_at,
                writable: probe.root.is_ok(),
                failure: probe.root.err(),
                folders_checked: probe.folders.len(),
            });
            if matches!(action, Some(Action::Recheck)) {
                history.apply(&probe);
            }
        }
        snapshot(preliminary, &history)
    })
    .await
    .map_err(ApiError::internal)
}

fn snapshot(preliminary: Preliminary, history: &pending::History) -> MediaAccess {
    let affected_works = history.failures.affected_works();
    let partial = affected_works > 0
        && preliminary.access == RootAccess::AppearsWritable
        && history.last_probe.is_none_or(|p| p.writable);
    let library = match preliminary.root {
        MediaRoot::Music => melodico_core::metrics::LibraryKind::Music,
        MediaRoot::Audiobooks => melodico_core::metrics::LibraryKind::Audiobook,
    };
    library.access(match preliminary.access {
        RootAccess::Unconfigured => "unconfigured",
        RootAccess::Unreachable | RootAccess::Unreadable => "unavailable",
        RootAccess::Inconclusive => "unknown",
        RootAccess::AppearsWritable if partial => "partial",
        RootAccess::ReadOnly | RootAccess::AppearsWritable => "accessible",
    });
    MediaAccess {
        preliminary,
        last_probe: history.last_probe,
        partial,
        affected_works,
        saves: None,
        retried: None,
        problems: history
            .failures
            .folders()
            .map(|(work_id, path, reason)| MediaProblem {
                work_id,
                folder: path.to_string_lossy().into_owned(),
                stage: history.failures.stage(work_id, path),
                reason,
            })
            .collect(),
    }
}

// Limit the wait for each root, including time queued behind an explicit
// probe. Keep its known issues and the last completed probe on timeout.
async fn bounded(
    access: &AccessChecks,
    root: MediaRoot,
    read: impl Future<Output = Result<MediaAccess, ApiError>>,
) -> Result<MediaAccess, ApiError> {
    if let Ok(result) = tokio::time::timeout(Duration::from_secs(3), read).await {
        return result;
    }
    let preliminary = Preliminary {
        root,
        access: RootAccess::Inconclusive,
        reason: Some(Reason::TimedOut),
        checked_at: crate::session::now(),
    };
    Ok(snapshot(preliminary, &access.for_root(root).history()))
}

/// Inspect permitted roots without creating a file or changing the last write test.
#[utoipa::path(
    get,
    path = "/api/admin/library/access",
    operation_id = "admin_library_access",
    tag = "admin",
    responses((status = 200, description = "Root permissions and known access problems", body = [MediaAccess]))
)]
pub(crate) async fn list(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
) -> Result<Response, ApiError> {
    let state = &state;
    let libraries = admin.access.libraries;
    let read = |root| async move {
        if libraries.contains(library(root)) {
            let mut result = bounded(&state.media_access, root, inspect(state, root, None)).await?;
            if configured(state, root).is_some() {
                result.saves = Some(super::retry::saves(state, root).await?);
            }
            Ok::<_, ApiError>(Some(result))
        } else {
            Ok(None)
        }
    };
    let (music, books) = tokio::join!(read(MediaRoot::Music), read(MediaRoot::Audiobooks));
    Ok(report(
        [music?, books?].into_iter().flatten().collect::<Vec<_>>(),
    ))
}

/// Test write access to one configured root without changing storage preferences.
/// A recheck also probes known failed folders. No client-supplied path is accepted.
#[utoipa::path(
    post,
    path = "/api/admin/library/access/{library}",
    operation_id = "admin_library_access_check",
    tag = "admin",
    params(("library" = MediaRoot, Path, description = "Configured library")),
    request_body = MediaCheck,
    responses((status = 200, description = "Current access and probe outcome", body = MediaAccess))
)]
pub(crate) async fn check(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(root): Path<MediaRoot>,
    Json(body): Json<MediaCheck>,
) -> Result<Response, ApiError> {
    Requirement::AdminIn(library(root)).check(Some(&admin))?;
    let mut result = inspect(&state, root, Some(body.action)).await?;
    if configured(&state, root).is_some() {
        result.saves = Some(super::retry::saves(&state, root).await?);
    }
    if matches!(body.action, Action::Recheck)
        && let Some(path) = configured(&state, root)
    {
        let prior = match root {
            MediaRoot::Music => melodico_scanner::transfer::queued(&state.db).await,
            MediaRoot::Audiobooks => melodico_scanner::book_sync::queued(&state.db).await,
        }
        .map_err(ApiError::internal)?;
        super::retry::recheck(&state, root, &path).await?;
        let after = super::retry::saves(&state, root).await?;
        result = snapshot(
            result.preliminary,
            &state.media_access.for_root(root).history(),
        );
        result.retried = Some(
            match root {
                MediaRoot::Music => {
                    melodico_scanner::transfer::results(&state.db, prior, after.pending).await
                }
                MediaRoot::Audiobooks => {
                    melodico_scanner::book_sync::results(&state.db, prior, after.pending).await
                }
            }
            .map_err(ApiError::internal)?,
        );
        result.saves = Some(after);
    }
    if matches!(body.action, Action::Recheck)
        && result.last_probe.is_some_and(|p| p.writable)
        && result.saves.as_ref().is_none_or(|s| s.pending == 0)
    {
        melodico_scanner::sync::issues::root_recovered(&state.db, root)
            .await
            .map_err(ApiError::internal)?;
    }
    Ok(report(result))
}

/// Reading notifications must not schedule write probes or retry pending work.
pub(super) async fn warning(state: &AppState, root: MediaRoot) -> Option<Reason> {
    let path = configured(state, root)?;
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        spawn_blocking(move || root.preliminary_at(Some(&path))),
    )
    .await;
    let Ok(Ok(check)) = result else {
        return Some(Reason::TimedOut);
    };
    check.reason.or_else(|| {
        state
            .media_access
            .for_root(root)
            .history()
            .last_probe?
            .failure
            .map(|f| f.reason)
    })
}

#[cfg(test)]
mod tests;

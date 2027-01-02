//! No counts, identifiers or work details outside the administrator's libraries.
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::Response,
};
use melodico_core::{access::Library, config::media::MediaRoot, events::Audience};
use melodico_scanner::sync::issues::{self, Access, IssueState, SyncIssues};
use serde::Deserialize;

use crate::{AppState, auth::RequireAdmin, error::ApiError};

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in=Query)]
pub(crate) struct IssueQuery {
    /// If set, only active metadata decisions for this music album, including ignored ones.
    /// Replaces the state filter.
    album_id: Option<i64>,
    state: Option<IssueState>,
    offset: Option<u32>,
    /// Zero returns only counters. At most 100 results per page.
    limit: Option<u32>,
}

async fn permitted(state: &AppState, RequireAdmin(admin): &RequireAdmin) -> Vec<Access> {
    let allowed = admin.access.libraries;
    let check = |library, root| async move {
        if allowed.contains(library) {
            Some(Access {
                root,
                reason: super::library_access::warning(state, root).await,
            })
        } else {
            None
        }
    };
    let (music, books) = tokio::join!(
        check(Library::Music, MediaRoot::Music),
        check(Library::Audiobooks, MediaRoot::Audiobooks)
    );
    [music, books].into_iter().flatten().collect()
}

#[utoipa::path(get,path="/api/admin/library/issues",operation_id="admin_sync_issues",tag="admin",
 params(IssueQuery),responses((status=200,description="Shared library notifications",body=SyncIssues)))]
pub(crate) async fn list(
    admin: RequireAdmin,
    State(state): State<AppState>,
    Query(query): Query<IssueQuery>,
) -> Result<Response, ApiError> {
    let allowed = permitted(&state, &admin).await;
    let offset = query.offset.unwrap_or_default();
    let limit = query.limit.unwrap_or(20);
    let result = if let Some(id) = query.album_id {
        issues::album_decisions(&state.db, &allowed, id, offset, limit).await
    } else {
        issues::list(
            &state.db,
            &allowed,
            query.state.unwrap_or_default(),
            offset,
            limit,
        )
        .await
    }
    .map_err(ApiError::internal)?;
    Ok(super::health::report(result))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
enum SyncAction {
    Ignore,
    Refresh,
    Edition,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SyncDecision {
    action: SyncAction,
}

#[utoipa::path(post,path="/api/admin/library/issues/{id}",operation_id="admin_sync_decide",tag="admin",
 params(("id"=i64,Path,description="Current notification")),request_body=SyncDecision,
 responses((status=204,description="Decision recorded"),(status=409,description="Refresh notifications before deciding")))]
pub(crate) async fn change(
    admin: RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<SyncDecision>,
) -> Result<StatusCode, ApiError> {
    let allowed = permitted(&state, &admin).await;
    let (ok, audience) = match input.action {
        SyncAction::Ignore => (
            issues::ignore(&state.db, &allowed, id).await,
            Audience::Admins,
        ),
        SyncAction::Refresh | SyncAction::Edition => {
            let confirm = matches!(input.action, SyncAction::Edition);
            let result = issues::recheck(
                &state.db,
                &allowed,
                id,
                state.music_dir.as_deref(),
                state.audiobooks_dir.as_deref(),
                confirm,
            )
            .await;
            (result, Audience::All)
        }
    };
    if !ok.map_err(ApiError::internal)? {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "issue_changed",
            "Refresh the list before trying again",
        ));
    }
    state
        .events
        .publish("library.changed", audience, &serde_json::json!({}));
    Ok(StatusCode::NO_CONTENT)
}

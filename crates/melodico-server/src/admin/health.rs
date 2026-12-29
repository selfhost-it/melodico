//! Read-only music diagnostics for admins. Keep the summary free of paths.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::header::CACHE_CONTROL;
use axum::response::{IntoResponse, Response};
use melodico_core::library::health::copies::{self, CopyPage, CopyTracks};
use melodico_core::library::health::unreadable::{self, IssuePage};
use melodico_core::library::health::{self, HealthQuery, MissingPage};
use serde::Serialize;

use crate::AppState;
use crate::auth::RequireAdmin;
use crate::error::ApiError;

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct LibraryHealth {
    /// Tracks marked missing and still retained.
    missing: i64,
    /// Unreadable entries and skipped names with retained details.
    unreadable: i64,
    /// Groups with at least two present files.
    copies: i64,
    /// Total files across those groups.
    copy_files: i64,
    /// Albums with unacknowledged gaps.
    incomplete: i64,
}

pub(super) fn report(data: impl Serialize) -> Response {
    ([(CACHE_CONTROL, "no-store")], Json(data)).into_response()
}

/// Counts from the music catalog. The scan status is available separately.
#[utoipa::path(
    get,
    path = "/api/admin/library/health",
    operation_id = "admin_library_health",
    tag = "admin",
    responses((status = 200, description = "Catalog counts", body = LibraryHealth))
)]
pub(crate) async fn summary(
    _: RequireAdmin,
    State(state): State<AppState>,
) -> Result<Response, ApiError> {
    let mut conn = state.db.read().begin().await.map_err(ApiError::internal)?;
    let missing = health::missing_count(&mut conn)
        .await
        .map_err(ApiError::internal)?;
    let unreadable = unreadable::count(&mut conn)
        .await
        .map_err(ApiError::internal)?;
    let (copies, copy_files) = copies::totals(&mut conn)
        .await
        .map_err(ApiError::internal)?;
    let incomplete = melodico_core::library::incomplete::count(&mut conn)
        .await
        .map_err(ApiError::internal)?;
    conn.commit().await.map_err(ApiError::internal)?;
    Ok(report(LibraryHealth {
        missing,
        unreadable,
        copies,
        copy_files,
        incomplete,
    }))
}

/// Retained missing tracks, oldest absence first, then by track id.
#[utoipa::path(
    get,
    path = "/api/admin/library/health/missing",
    operation_id = "admin_library_health_missing",
    tag = "admin",
    params(HealthQuery),
    responses((status = 200, description = "Missing tracks", body = MissingPage))
)]
pub(crate) async fn missing(
    _: RequireAdmin,
    State(state): State<AppState>,
    Query(query): Query<HealthQuery>,
) -> Result<Response, ApiError> {
    Ok(report(health::missing(&state.db, &query).await?))
}

/// Current read issues with the scope of the last successful music scan.
#[utoipa::path(
    get,
    path = "/api/admin/library/health/unreadable",
    operation_id = "admin_library_health_unreadable",
    tag = "admin",
    params(HealthQuery),
    responses((status = 200, description = "Read issues", body = IssuePage))
)]
pub(crate) async fn unreadable(
    _: RequireAdmin,
    State(state): State<AppState>,
    Query(query): Query<HealthQuery>,
) -> Result<Response, ApiError> {
    Ok(report(unreadable::page(&state.db, &query).await?))
}

/// Possible file copies, largest groups first. Paths are fetched only on expansion.
#[utoipa::path(
    get,
    path = "/api/admin/library/health/copies",
    operation_id = "admin_library_health_copies",
    tag = "admin",
    params(HealthQuery),
    responses((status = 200, description = "Groups of possible copies", body = CopyPage))
)]
pub(crate) async fn copies(
    _: RequireAdmin,
    State(state): State<AppState>,
    Query(query): Query<HealthQuery>,
) -> Result<Response, ApiError> {
    Ok(report(copies::groups(&state.db, &query).await?))
}

/// Present tracks in one candidate group.
#[utoipa::path(
    get,
    path = "/api/admin/library/health/copies/{id}",
    operation_id = "admin_library_health_copy_files",
    tag = "admin",
    params(("id" = i64, Path, description = "Group representative"), HealthQuery),
    responses((status = 200, description = "Files in a group", body = CopyTracks),
              (status = 404, description = "The group no longer exists"))
)]
pub(crate) async fn copy_files(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<HealthQuery>,
) -> Result<Response, ApiError> {
    Ok(report(copies::tracks(&state.db, id, &query).await?))
}

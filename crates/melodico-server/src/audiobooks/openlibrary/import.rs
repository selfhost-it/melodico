//! Download first, then hold the database writer only for the local import.
use super::{
    images::{author_photo, book_cover},
    openlibrary_error,
    preview::select,
};
use crate::{AppState, auth::CurrentUser, error::ApiError};
use axum::http::StatusCode;
use axum::{
    Json,
    extract::{Path, State},
};
use melodico_core::{
    books::{
        OPEN_LIBRARY,
        import::{self, CoverChoice, Mode, Plan},
    },
    events::Audience,
    metrics::providers::{CoverChoice as Artwork, metadata_import},
};
use melodico_providers::openlibrary::Fetch;
use melodico_scanner::{book_sync, credits};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[schema(as=OpenLibraryImportRequest)]
pub(crate) struct ImportRequest {
    work_id: String,
    edition_id: Option<String>,
    #[serde(default)]
    mode: Mode,
    use_cover: bool,
    #[serde(default)]
    refresh: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(as=OpenLibraryImport)]
pub(crate) struct Imported {
    /// Opaque identifier of this import, required to undo it.
    revision: String,
    work_id: String,
    title: String,
    authors: Vec<String>,
    cover: bool,
    /// True only when a requested cover was offered but could not be downloaded or decoded.
    cover_failed: bool,
    linked: usize,
}

/// Apply the selection, optionally downloading fresh metadata first.
#[utoipa::path(post,path="/api/audiobooks/{id}/openlibrary/import",operation_id="openlibrary_import",
    tag="audiobooks",params(("id"=i64,Path)),request_body=ImportRequest,
    responses((status=200,body=Imported)))]
pub(crate) async fn import(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<ImportRequest>,
) -> Result<Json<Imported>, ApiError> {
    metadata_import(apply(state, viewer, id, req)).await
}

async fn apply(
    state: AppState,
    viewer: CurrentUser,
    id: i64,
    req: ImportRequest,
) -> Result<Json<Imported>, ApiError> {
    import::file_values(&state.db, id).await?;
    let archive = &state.openlibrary;
    let fetch = if req.refresh {
        Fetch::Fresh
    } else {
        Fetch::Saved
    };
    let selected = select(archive, &req.work_id, req.edition_id.as_deref(), 0, fetch).await?;
    let cover = match selected.cover_id {
        None => CoverChoice::NoOffer,
        Some(_) if !req.use_cover => CoverChoice::Files,
        Some(id) => book_cover(archive.cover(id).await)
            .await
            .map_or(CoverChoice::Unavailable, CoverChoice::Imported),
    };
    let mut authors = Vec::new();
    for author in selected.authors {
        let photo = author_photo(archive, &author, Fetch::Saved)
            .await
            .ok()
            .flatten();
        authors.push((author, photo));
    }
    archive
        .client
        .check_enabled()
        .await
        .map_err(openlibrary_error)?;
    let plan = Plan {
        book_id: id,
        user_id: viewer.user_id,
        provider: OPEN_LIBRARY,
        mode: req.mode,
        work: &selected.work,
        rating: selected.rating,
        edition_count: selected.editions.total,
        edition: selected.edition.as_ref(),
        authors: &authors,
        cover,
        norm: credits::norm,
    };
    let (applied, revision) = book_sync::apply(
        &state.db,
        state.audiobooks_dir.as_deref(),
        &state.data_dir,
        &plan,
    )
    .await?
    .ok_or_else(denied)?;
    let cover_failed = matches!(plan.cover, CoverChoice::Unavailable);
    match plan.cover {
        _ if !req.use_cover => Artwork::Skipped,
        CoverChoice::NoOffer => Artwork::NoOffer,
        CoverChoice::Files => Artwork::Skipped,
        CoverChoice::Unavailable => Artwork::Failed,
        CoverChoice::Imported(_) => Artwork::Imported,
    }
    .record();
    state.events.publish(
        "library.changed",
        Audience::All,
        &serde_json::json!({"audiobooks":[id]}),
    );
    Ok(Json(Imported {
        revision,
        work_id: selected.work.id,
        title: selected.work.title,
        authors: authors.into_iter().map(|(a, _)| a.name).collect(),
        cover: applied.cover,
        cover_failed,
        linked: applied.linked,
    }))
}

fn denied() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "forbidden",
        "Audiobook administration is required",
    )
}

#[derive(Deserialize, ToSchema)]
#[schema(as=OpenLibraryUndoRequest)]
pub(crate) struct UndoRequest {
    revision: String,
}

#[utoipa::path(delete,path="/api/audiobooks/{id}/openlibrary/import",operation_id="openlibrary_undo",
    tag="audiobooks",params(("id"=i64,Path)),
    request_body=UndoRequest,
    responses((status=204,description="Imported values removed"),
              (status=409,description="The selected import is no longer current")))]
pub(crate) async fn undo(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<UndoRequest>,
) -> Result<StatusCode, ApiError> {
    match book_sync::undo(
        &state.db,
        state.audiobooks_dir.as_deref(),
        &state.data_dir,
        id,
        viewer.user_id,
        &req.revision,
    )
    .await?
    {
        book_sync::Undo::Forbidden => return Err(denied()),
        book_sync::Undo::Stale => {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "stale_import",
                "The selected import is no longer current",
            ));
        }
        book_sync::Undo::Done => {}
    }
    state.events.publish(
        "library.changed",
        Audience::All,
        &serde_json::json!({"audiobooks":[id]}),
    );
    Ok(StatusCode::NO_CONTENT)
}

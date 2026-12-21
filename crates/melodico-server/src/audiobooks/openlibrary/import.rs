//! Download first, then hold the database writer only for the local import.
use super::{
    images::{author_photo, book_cover},
    openlibrary_error,
    preview::select,
};
use crate::{AppState, auth::CurrentUser, error::ApiError};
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
};
use melodico_providers::openlibrary::Fetch;
use melodico_scanner::credits;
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
    let applied = import::apply(&state.db, &plan).await?;
    let cover_failed = matches!(plan.cover, CoverChoice::Unavailable);
    state.events.publish(
        "library.changed",
        Audience::All,
        &serde_json::json!({"audiobooks":[id]}),
    );
    Ok(Json(Imported {
        work_id: selected.work.id,
        title: selected.work.title,
        authors: authors.into_iter().map(|(a, _)| a.name).collect(),
        cover: applied.cover,
        cover_failed,
        linked: applied.linked,
    }))
}

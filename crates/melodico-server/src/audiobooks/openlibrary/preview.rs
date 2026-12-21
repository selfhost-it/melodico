//! The selection and comparison shared by preview and import.
use super::{authors, cover_id, invalid, openlibrary_error};
use crate::{AppState, error::ApiError};
use axum::{
    Json,
    extract::{Path, State},
};
use melodico_core::books::{
    import::{self, Mode, Row},
    model::{Author, Edition, Rating, Work},
};
use melodico_providers::openlibrary::{Archive, Error, Fetch};
use melodico_scanner::credits;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[schema(as=OpenLibraryPreviewRequest)]
pub(crate) struct PreviewRequest {
    work_id: String,
    edition_id: Option<String>,
    #[serde(default)]
    mode: Mode,
    #[serde(default)]
    editions_offset: u32,
}

#[derive(Serialize, ToSchema)]
#[schema(as=OpenLibraryEditions)]
pub(super) struct Editions {
    pub total: u64,
    offset: u32,
    items: Vec<Edition>,
}

#[derive(Serialize, ToSchema)]
#[schema(as=OpenLibraryPreview)]
pub(crate) struct Preview {
    work: Work,
    rating: Option<Rating>,
    editions: Editions,
    mode: Mode,
    fields: Vec<Row>,
    cover_id: Option<i64>,
}

pub(super) struct Selection {
    pub work: Work,
    pub rating: Option<Rating>,
    pub editions: Editions,
    pub edition: Option<Edition>,
    pub authors: Vec<Author>,
    pub cover_id: Option<i64>,
}

pub(in crate::audiobooks) fn valid(id: &str, suffix: char) -> bool {
    id.strip_prefix("OL")
        .and_then(|s| s.strip_suffix(suffix))
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
}

pub(super) async fn select(
    archive: &Archive,
    work_id: &str,
    edition_id: Option<&str>,
    offset: u32,
    fetch: Fetch,
) -> Result<Selection, ApiError> {
    if !valid(work_id, 'W') {
        return Err(invalid("invalid work_id"));
    }
    if edition_id.is_some_and(|id| !valid(id, 'M')) {
        return Err(invalid("invalid edition_id"));
    }
    if offset > 10_000 {
        return Err(invalid("editions_offset exceeds 10000"));
    }
    archive
        .client
        .check_enabled()
        .await
        .map_err(openlibrary_error)?;
    let mut work = archive
        .work(work_id, fetch)
        .await
        .map_err(openlibrary_error)?;
    let rating = match archive.ratings(&work.id, fetch).await {
        Err(Error::NotFound) => None,
        result => result.map_err(openlibrary_error)?,
    };
    let page = archive
        .editions(&work.id, offset, fetch)
        .await
        .map_err(openlibrary_error)?;
    let edition = if let Some(id) = edition_id {
        let edition = archive
            .edition(id, fetch)
            .await
            .map_err(openlibrary_error)?;
        let mismatch = || invalid("edition_id does not belong to work_id");
        let parent = edition.work_id.as_ref().ok_or_else(mismatch)?;
        if parent != &work.id && !work.aliases.contains(parent) {
            // An ISBN lookup can resolve an alias before the UI posts the canonical work id.
            let previous = archive
                .saved_work(parent)
                .await
                .filter(|w| w.id == work.id)
                .ok_or_else(mismatch)?;
            work.aliases.extend(previous.aliases);
        }
        Some(edition)
    } else {
        None
    };
    let authors = authors(archive, &work, fetch)
        .await
        .map_err(openlibrary_error)?;
    let cover_id = cover_id(&work, edition.as_ref());
    Ok(Selection {
        work,
        rating,
        editions: Editions {
            total: page.total,
            offset,
            items: page.items,
        },
        edition,
        authors,
        cover_id,
    })
}

/// Compare a work and optional edition with the latest file metadata.
#[utoipa::path(post,path="/api/audiobooks/{id}/openlibrary/preview",operation_id="openlibrary_preview",
    tag="audiobooks",params(("id"=i64,Path)),request_body=PreviewRequest,
    responses((status=200,body=Preview)))]
pub(crate) async fn preview(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<PreviewRequest>,
) -> Result<Json<Preview>, ApiError> {
    let file = import::file_values(&state.db, id).await?;
    let selected = select(
        &state.openlibrary,
        &req.work_id,
        req.edition_id.as_deref(),
        req.editions_offset,
        Fetch::Saved,
    )
    .await?;
    let offer = import::offered(&selected.work, selected.authors.iter());
    let fields = import::rows(&file, &offer, req.mode, credits::norm);
    Ok(Json(Preview {
        work: selected.work,
        rating: selected.rating,
        editions: selected.editions,
        mode: req.mode,
        fields,
        cover_id: selected.cover_id,
    }))
}

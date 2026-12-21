//! Search remotely on request and serve linked author details from the library.
use super::{field, images::author_photo, invalid, openlibrary_error, preview::valid};
use crate::{AppState, audiobooks::authors, error::ApiError};
use axum::{
    Json,
    extract::{Path, State},
};
use melodico_core::{
    audiobooks::authors::detail,
    books::{authors as catalog, model::AuthorSummary, store::AuthorMetadata},
};
use melodico_providers::openlibrary::Fetch;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[schema(as=OpenLibraryAuthorSearchRequest)]
pub(crate) struct SearchRequest {
    q: Option<String>,
    page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
#[schema(as=OpenLibraryAuthorSearch)]
pub(crate) struct Search {
    query: String,
    page: u32,
    total: u64,
    results: Vec<AuthorSummary>,
}

#[utoipa::path(post,path="/api/audiobooks/authors/{id}/openlibrary/search",operation_id="openlibrary_author_search",
    tag="audiobooks",params(("id"=i64,Path)),request_body=SearchRequest,
    responses((status=200,body=Search)))]
pub(crate) async fn search(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<SearchRequest>,
) -> Result<Json<Search>, ApiError> {
    let local = detail(&state.db, id).await?;
    let page = req.page.unwrap_or(1);
    if !(1..=50).contains(&page) {
        return Err(invalid("page must be between 1 and 50"));
    }
    let query = field(req.q.as_deref(), "q exceeds 200 characters")?.unwrap_or(local.name);
    let client = &state.openlibrary.client;
    client.check_enabled().await.map_err(openlibrary_error)?;
    let found = client
        .search_authors(&query, page)
        .await
        .map_err(openlibrary_error)?;
    Ok(Json(Search {
        query,
        page,
        total: found.total,
        results: found.items,
    }))
}

#[derive(Deserialize, ToSchema)]
#[schema(as=OpenLibraryAuthorLink)]
pub(crate) struct Link {
    author_id: String,
    #[serde(default)]
    refresh: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(as=OpenLibraryAuthorLinked)]
pub(crate) struct Linked {
    #[serde(flatten)]
    metadata: AuthorMetadata,
    /// The metadata was saved but the photo could not be downloaded or decoded.
    photo_failed: bool,
}

#[utoipa::path(put,path="/api/audiobooks/authors/{id}/openlibrary",operation_id="openlibrary_author_link",
    tag="audiobooks",params(("id"=i64,Path)),request_body=Link,
    responses((status=200,body=Linked)))]
pub(crate) async fn link(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<Link>,
) -> Result<Json<Linked>, ApiError> {
    detail(&state.db, id).await?;
    if !valid(&req.author_id, 'A') {
        return Err(invalid("invalid author_id"));
    }
    let archive = &state.openlibrary;
    archive
        .client
        .check_enabled()
        .await
        .map_err(openlibrary_error)?;
    let fetch = if req.refresh {
        Fetch::Fresh
    } else {
        Fetch::Saved
    };
    let author = archive
        .author(&req.author_id, fetch)
        .await
        .map_err(openlibrary_error)?;
    let mut works = archive
        .author_works(&author.id, 0, fetch)
        .await
        .map_err(openlibrary_error)?;
    works.items.truncate(50);
    let photo = author_photo(archive, &author, fetch).await;
    let portrait = match &photo {
        Ok(Some(image)) => catalog::Photo::Available(image),
        Ok(None) => catalog::Photo::Missing,
        Err(_) => catalog::Photo::Failed,
    };
    archive
        .client
        .check_enabled()
        .await
        .map_err(openlibrary_error)?;
    let metadata = catalog::link(&state.db, id, &author, portrait, &works).await?;
    authors::changed(&state, id);
    Ok(Json(Linked {
        metadata,
        photo_failed: photo.is_err(),
    }))
}

#[utoipa::path(get,path="/api/audiobooks/authors/{id}/metadata",operation_id="audiobooks_author_metadata",
    tag="audiobooks",params(("id"=i64,Path)), responses((status=200,body=AuthorMetadata)))]
pub(crate) async fn metadata(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<AuthorMetadata>, ApiError> {
    Ok(Json(catalog::metadata(&state.db, id).await?))
}

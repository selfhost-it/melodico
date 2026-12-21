//! User-initiated book metadata requests.
pub(crate) mod authors;
pub(crate) mod images;
pub(crate) mod import;
pub(crate) mod preview;

use crate::{AppState, auth::CurrentUser, error::ApiError};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use melodico_core::{
    audiobooks,
    books::{
        import::MAX_AUTHORS,
        model::{Author, AuthorRef, Edition, Page, Work, WorkSummary},
    },
    library,
};
use melodico_providers::openlibrary::{
    Archive, Error, Fetch, WorkSearch,
    query::{self, Query},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub(crate) fn openlibrary_error(error: Error) -> ApiError {
    match error {
        Error::Disabled => ApiError::new(
            StatusCode::CONFLICT,
            "openlibrary_disabled",
            error.to_string(),
        ),
        Error::NotFound => library::Error::NotFound.into(),
        Error::Client(_) | Error::Storage(_) => ApiError::internal(error),
        e => {
            tracing::warn!(error=%e,"Open Library did not answer");
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "openlibrary_unreachable",
                e.to_string(),
            )
        }
    }
}

fn invalid(message: &'static str) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", message)
}

#[derive(Deserialize, ToSchema)]
#[schema(as=OpenLibrarySearchRequest)]
pub(crate) struct SearchRequest {
    q: Option<String>,
    title: Option<String>,
    author: Option<String>,
    page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
#[schema(as=OpenLibrarySearch)]
pub(crate) struct Search {
    query: String,
    page: u32,
    total: u64,
    results: Vec<WorkSummary>,
}

fn field(text: Option<&str>, name: &'static str) -> Result<Option<String>, ApiError> {
    let value = text.map(str::trim).filter(|s| !s.is_empty());
    if value.is_some_and(|s| s.chars().count() > 200) {
        return Err(invalid(name));
    }
    Ok(value.map(str::to_owned))
}

/// Search by words, title and/or author, ISBN, work or edition. Empty input uses the book tags.
#[utoipa::path(post,path="/api/audiobooks/{id}/openlibrary/search",operation_id="openlibrary_search",
    tag="audiobooks",params(("id"=i64,Path)),request_body=SearchRequest,
    responses((status=200,body=Search)))]
pub(crate) async fn search(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<SearchRequest>,
) -> Result<Json<Search>, ApiError> {
    let book = audiobooks::detail(&state.db, viewer.user_id, id)
        .await?
        .book;
    let page = req.page.unwrap_or(1);
    if !(1..=50).contains(&page) {
        return Err(invalid("page must be between 1 and 50"));
    }
    let mut fields = WorkSearch {
        q: field(req.q.as_deref(), "q exceeds 200 characters")?,
        title: field(req.title.as_deref(), "title exceeds 200 characters")?,
        author: field(req.author.as_deref(), "author exceeds 200 characters")?,
    };
    let archive = &state.openlibrary;
    archive
        .client
        .check_enabled()
        .await
        .map_err(openlibrary_error)?;
    let (query, found) = if let Some(q) = fields.q.take() {
        let result = match query::parse(&q) {
            Query::Words(words) => {
                archive
                    .client
                    .search_works(
                        &WorkSearch {
                            q: Some(words),
                            ..WorkSearch::default()
                        },
                        page,
                    )
                    .await
            }
            direct => direct_search(archive, direct).await,
        };
        (q, result)
    } else {
        if fields.title.is_none() && fields.author.is_none() {
            fields.title = Some(book.title);
            fields.author = book.authors.into_iter().next();
        }
        let query = fields
            .title
            .iter()
            .chain(&fields.author)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        (query, archive.client.search_works(&fields, page).await)
    };
    let Page { total, items } = match found {
        Err(Error::NotFound) => Page {
            total: 0,
            items: vec![],
        },
        result => result.map_err(openlibrary_error)?,
    };
    Ok(Json(Search {
        query,
        page,
        total,
        results: items,
    }))
}

async fn direct_search(archive: &Archive, query: Query) -> Result<Page<WorkSummary>, Error> {
    let (work_id, edition) = match query {
        Query::Work(id) => (id, None),
        Query::Edition(id) => from_edition(archive.edition(&id, Fetch::Saved).await?)?,
        Query::Isbn(isbn) => from_edition(
            archive
                .edition_by_isbn(&isbn)
                .await?
                .ok_or(Error::NotFound)?,
        )?,
        Query::Words(_) => unreachable!(),
    };
    let work = archive.work(&work_id, Fetch::Saved).await?;
    let authors = authors(archive, &work, Fetch::Saved)
        .await?
        .into_iter()
        .map(|a| AuthorRef {
            id: a.id,
            name: a.name,
        })
        .collect();
    let cover_id = cover_id(&work, edition.as_ref());
    let item = WorkSummary {
        id: work.id,
        title: work.title,
        subtitle: work.subtitle,
        authors,
        first_publish_year: work.first_publish_year,
        edition_count: None,
        languages: edition.as_ref().map_or_default(|e| e.languages.clone()),
        cover_id,
        edition_id: edition.map(|e| e.id),
    };
    Ok(Page {
        total: 1,
        items: vec![item],
    })
}

fn from_edition(edition: Edition) -> Result<(String, Option<Edition>), Error> {
    Ok((
        edition.work_id.clone().ok_or(Error::NotFound)?,
        Some(edition),
    ))
}

fn cover_id(work: &Work, edition: Option<&Edition>) -> Option<i64> {
    edition
        .and_then(|e| e.cover_ids.first())
        .or_else(|| work.cover_ids.first())
        .copied()
}

async fn authors(archive: &Archive, work: &Work, fetch: Fetch) -> Result<Vec<Author>, Error> {
    let mut authors = Vec::<Author>::new();
    for id in work.author_ids.iter().take(MAX_AUTHORS) {
        if authors
            .iter()
            .any(|a| a.id == *id || a.aliases.contains(id))
        {
            continue;
        }
        match archive.author(id, fetch).await {
            Ok(author) => {
                if let Some(existing) = authors.iter_mut().find(|a| a.id == author.id) {
                    existing.aliases.extend(author.aliases);
                } else {
                    authors.push(author);
                }
            }
            Err(Error::NotFound) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(authors)
}

#[cfg(test)]
mod tests;

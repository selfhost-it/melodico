pub(crate) mod image;

use crate::{AppState, auth::CurrentUser, error::ApiError};
use axum::{
    Json,
    extract::{Path, State},
};
use melodico_core::audiobooks::authors::{
    self, AudiobookAuthorDetail, AudiobookAuthorEdit, AudiobookAuthors, AudiobookSimilarAuthor,
};

/// Authors of available audiobooks, in ID order.
#[utoipa::path(
    get, path = "/api/audiobooks/authors", operation_id = "audiobooks_authors",
    tag = "audiobooks", responses((status = 200, body = AudiobookAuthors))
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    _: CurrentUser,
) -> Result<Json<AudiobookAuthors>, ApiError> {
    Ok(Json(authors::list(&state.db).await?))
}

/// Authors who share a genre, their matching book counts and titles for locale-aware portraits.
#[utoipa::path(
    get, path = "/api/audiobooks/authors/{id}/similar", operation_id = "audiobooks_similar_authors",
    tag = "audiobooks", params(("id" = i64, Path)),
    responses((status = 200, body = [AudiobookSimilarAuthor]))
)]
pub(crate) async fn similar(
    State(state): State<AppState>,
    _: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<Vec<AudiobookSimilarAuthor>>, ApiError> {
    Ok(Json(authors::similar(&state.db, id).await?))
}

/// A credited author's display and original names, portrait and biography.
#[utoipa::path(
    get, path = "/api/audiobooks/authors/{id}", operation_id = "audiobooks_author",
    tag = "audiobooks", params(("id" = i64, Path)),
    responses((status = 200, body = AudiobookAuthorDetail))
)]
pub(crate) async fn detail(
    State(state): State<AppState>,
    _: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<AudiobookAuthorDetail>, ApiError> {
    Ok(Json(authors::detail(&state.db, id).await?))
}

pub(super) fn changed(state: &AppState, id: i64) {
    state.events.publish(
        "library.changed",
        melodico_core::events::Audience::All,
        &serde_json::json!({"audiobook_authors": [id]}),
    );
}

/// Change the display or sort name without changing the credits on any book.
#[utoipa::path(
    patch, path = "/api/audiobooks/authors/{id}", operation_id = "audiobooks_author_edit",
    tag = "audiobooks", params(("id" = i64, Path)), request_body = AudiobookAuthorEdit,
    responses((status = 200, body = AudiobookAuthorDetail))
)]
pub(crate) async fn edit(
    State(state): State<AppState>,
    _: CurrentUser,
    Path(id): Path<i64>,
    Json(changes): Json<AudiobookAuthorEdit>,
) -> Result<Json<AudiobookAuthorDetail>, ApiError> {
    let updated = authors::edit(&state.db, id, &changes).await?;
    changed(&state, id);
    Ok(Json(updated))
}

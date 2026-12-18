use super::{Route, route};
use crate::{
    audiobooks::{self, bookmarks, media},
    auth::require_library,
};
use axum::http::Method as M;
use melodico_core::access::Library;

pub(super) fn routes() -> Vec<Route> {
    let books = require_library(Library::Audiobooks);
    vec![
        route(M::GET, "/audiobooks", books, audiobooks::list),
        route(M::GET, "/audiobooks/bookmarks", books, bookmarks::recent),
        route(M::GET, "/audiobooks/{id}", books, audiobooks::detail),
        route(
            M::PUT,
            "/audiobooks/{id}/progress",
            books,
            audiobooks::progress,
        ),
        route(
            M::GET,
            "/audiobooks/{id}/files/{file_id}/stream",
            books,
            media::stream,
        )
        .stream(),
        route(M::GET, "/audiobooks/{id}/cover", books, media::cover),
        route(M::GET, "/audiobooks/{id}/bookmarks", books, bookmarks::list),
        route(
            M::POST,
            "/audiobooks/{id}/bookmarks",
            books,
            bookmarks::create,
        ),
        route(
            M::PATCH,
            "/audiobooks/{id}/bookmarks/{bookmark_id}",
            books,
            bookmarks::edit,
        ),
        route(
            M::DELETE,
            "/audiobooks/{id}/bookmarks/{bookmark_id}",
            books,
            bookmarks::delete,
        ),
    ]
}

use super::{Route, route};
use crate::{
    audiobooks::{self, authors, bookmarks, download, favorites, media, openlibrary, ratings},
    auth::{Requirement, contribute_in, require_in, require_library},
};
use axum::http::Method as M;
use melodico_core::access::{Library, Permission};

pub(super) fn routes() -> Vec<Route> {
    let books = require_library(Library::Audiobooks);
    let change = contribute_in(Library::Audiobooks);
    let mut routes = vec![
        route(M::GET, "/audiobooks", books, audiobooks::list),
        route(M::GET, "/audiobooks/bookmarks", books, bookmarks::recent),
        route(M::GET, "/audiobooks/{id}", books, audiobooks::detail),
        route(
            M::DELETE,
            "/audiobooks/{id}/progress",
            books,
            audiobooks::clear,
        ),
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
        route(
            M::GET,
            "/audiobooks/{id}/download",
            require_in(Permission::DownloadOriginals, Library::Audiobooks),
            download::book,
        )
        .stream(),
        route(M::PUT, "/audiobooks/{id}/rating", change, ratings::set),
        route(M::PUT, "/audiobooks/{id}/favorite", change, favorites::add),
        route(
            M::DELETE,
            "/audiobooks/{id}/favorite",
            change,
            favorites::remove,
        ),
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
    ];
    routes.extend(edit_routes());
    routes.extend(author_routes());
    routes
}

fn edit_routes() -> Vec<Route> {
    let edit = Requirement::AdminIn(Library::Audiobooks);
    vec![
        route(
            M::GET,
            "/admin/library/audiobooks/{id}/comparison",
            edit,
            crate::admin::resolution::books::compare,
        ),
        route(
            M::POST,
            "/admin/library/audiobooks/{id}/comparison",
            edit,
            crate::admin::resolution::books::apply,
        ),
        route(
            M::POST,
            "/audiobooks/{id}/openlibrary/search",
            edit,
            openlibrary::search,
        ),
        route(
            M::POST,
            "/audiobooks/{id}/openlibrary/preview",
            edit,
            openlibrary::preview::preview,
        ),
        route(
            M::DELETE,
            "/audiobooks/{id}/openlibrary/import",
            edit,
            openlibrary::import::undo,
        ),
        route(
            M::POST,
            "/audiobooks/{id}/openlibrary/import",
            edit,
            openlibrary::import::import,
        ),
        route(
            M::GET,
            "/openlibrary/covers/{id}",
            edit,
            openlibrary::images::cover,
        ),
    ]
}

fn author_routes() -> Vec<Route> {
    let books = require_library(Library::Audiobooks);
    let edit = Requirement::AdminIn(Library::Audiobooks);
    vec![
        route(M::GET, "/audiobooks/authors", books, authors::list),
        route(
            M::POST,
            "/audiobooks/authors/{id}/openlibrary/search",
            edit,
            openlibrary::authors::search,
        ),
        route(
            M::PUT,
            "/audiobooks/authors/{id}/openlibrary",
            edit,
            openlibrary::authors::link,
        ),
        route(
            M::GET,
            "/audiobooks/authors/{id}/metadata",
            books,
            openlibrary::authors::metadata,
        ),
        route(
            M::GET,
            "/audiobooks/authors/{id}/image",
            books,
            authors::image::get,
        ),
        route(
            M::PUT,
            "/audiobooks/authors/{id}/image",
            edit,
            authors::image::upload,
        )
        .upload(),
        route(
            M::DELETE,
            "/audiobooks/authors/{id}/image",
            edit,
            authors::image::remove,
        ),
        route(
            M::GET,
            "/audiobooks/authors/{id}/similar",
            books,
            authors::similar,
        ),
        route(M::GET, "/audiobooks/authors/{id}", books, authors::detail),
        route(M::PATCH, "/audiobooks/authors/{id}", edit, authors::edit),
    ]
}

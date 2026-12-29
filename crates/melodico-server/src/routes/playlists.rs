//! The routes of the playlists: reading needs the music library; creating, copying and
//! changing need a contributor of the music library, and admins may change shared covers.

use axum::http::Method;
use melodico_core::access::Library;

use super::{Route, route};
use crate::auth::{contribute_in, require_library};
use crate::images;
use crate::playlists::{self, ai_cover, covers, smart, tracks};

/// The routes of the playlists.
pub(super) fn routes() -> Vec<Route> {
    use Method as M;
    let listen = require_library(Library::Music);
    let change = contribute_in(Library::Music);
    vec![
        route(M::GET, "/playlists", listen, playlists::list),
        route(M::POST, "/playlists", change, playlists::create),
        route(M::GET, "/playlists/{id}", listen, playlists::show),
        route(
            M::GET,
            "/playlists/{id}/unavailable",
            listen,
            playlists::unavailable,
        ),
        route(M::POST, "/playlists/{id}/played", listen, playlists::played),
        route(M::PATCH, "/playlists/{id}", change, playlists::update),
        route(M::DELETE, "/playlists/{id}", change, playlists::delete),
        route(M::POST, "/playlists/{id}/copy", change, playlists::copy),
        route(M::POST, "/playlists/{id}/tracks", change, tracks::add),
        route(
            M::DELETE,
            "/playlists/{id}/tracks/{position}",
            change,
            tracks::remove,
        ),
        route(M::POST, "/playlists/{id}/move", change, tracks::move_to),
        route(M::GET, "/playlists/{id}/covers", change, covers::panel),
        route(
            M::POST,
            "/playlists/{id}/covers/upload",
            change,
            covers::upload,
        )
        .upload(),
        route(M::PUT, "/playlists/{id}/cover", change, covers::choose),
        route(
            M::DELETE,
            "/playlists/{id}/covers/{image}",
            change,
            covers::delete,
        ),
        route(
            M::GET,
            "/images/playlist/{id}/covers/{image}",
            listen,
            covers::thumbnail,
        ),
        route(
            M::POST,
            "/playlists/{id}/cover/prompt",
            change,
            ai_cover::prompt,
        ),
        // The image model may take longer than the API timeout: its own timeout bounds it.
        route(
            M::POST,
            "/playlists/{id}/covers/generate",
            change,
            ai_cover::generate,
        )
        .stream(),
        route(M::GET, "/images/playlist/{id}", listen, images::playlist),
        route(M::GET, "/smart/artists", listen, smart::artists),
        route(M::POST, "/smart/preview", listen, smart::preview),
    ]
}

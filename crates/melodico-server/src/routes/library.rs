//! The routes of the music library: listening (the play queue among it) needs the music library, changing what the
//! user did with it needs a contributor of the music library, downloading the original files needs
//! the permission `download_originals` too.

use axum::http::Method;
use melodico_core::access::{Library, Permission};

use super::{Route, route};
use crate::admin::recordings;
use crate::auth::{Requirement, contribute_in, require_in, require_library};
use crate::library::lyrics::replace::{confirm, preview};
use crate::library::{
    albums, artists, deezer, download, folders, lyrics, now_playing, plays, stream, tracks,
    user_data, waveform,
};
use crate::{images, mixes, queue};

/// The routes of the music library.
pub(super) fn routes() -> Vec<Route> {
    use Method as M;
    let listen = require_library(Library::Music);
    let save = require_in(Permission::DownloadOriginals, Library::Music);
    let edit = Requirement::AdminIn(Library::Music);
    let recordings = "/admin/library/albums/{id}/recordings";
    let mut routes = vec![
        route(M::GET, "/library/summary", listen, albums::summary),
        route(M::GET, recordings, edit, recordings::review),
        route(M::POST, recordings, edit, recordings::apply),
        route(M::GET, "/albums", listen, albums::list),
        route(M::GET, "/albums/{id}", listen, albums::show),
        route(
            M::POST,
            "/albums/{id}/opened",
            listen,
            crate::library::visit::opened,
        ),
        // A download takes as long as the client needs: no API timeout.
        route(M::GET, "/albums/{id}/download", save, download::album).stream(),
        route(M::POST, "/albums/{id}/deezer/search", edit, deezer::search),
        route(
            M::POST,
            "/albums/{id}/deezer/preview",
            edit,
            deezer::preview::preview,
        ),
        route(
            M::POST,
            "/albums/{id}/deezer/match",
            edit,
            deezer::matching::matches,
        ),
        route(
            M::POST,
            "/albums/{id}/deezer/import",
            edit,
            deezer::import::import,
        ),
        route(
            M::POST,
            "/albums/{id}/deezer/restore",
            edit,
            deezer::import::restore,
        ),
        route(
            M::GET,
            "/deezer/albums/{id}/cover",
            edit,
            images::deezer_album,
        ),
        route(M::GET, "/artists", listen, artists::list),
        route(M::GET, "/artists/{id}", listen, artists::show),
        route(
            M::POST,
            "/artists/{id}/deezer/search",
            edit,
            deezer::artist::search,
        ),
        route(M::PUT, "/artists/{id}/image", edit, deezer::artist::image),
        route(
            M::GET,
            "/deezer/artists/{id}/picture",
            edit,
            images::deezer_artist,
        ),
        route(M::GET, "/tracks", listen, tracks::list),
        route(M::GET, "/tracks/count", listen, tracks::count),
        route(
            M::POST,
            "/tracks/{id}/started",
            listen,
            crate::library::visit::started,
        ),
        // The waveform may take longer than the usual 30 s, including time in the queue.
        route(M::GET, "/tracks/{id}/waveform", listen, waveform::show).stream(),
        // A track plays as long as the listener wants: no API timeout.
        route(M::GET, "/tracks/{id}/stream", listen, stream::stream).stream(),
        route(M::GET, "/tracks/{id}/download", save, download::track).stream(),
        route(M::GET, "/genres", listen, tracks::genres),
        route(M::GET, "/me/mixes", listen, mixes::list),
        route(M::GET, "/mixes/{kind}", listen, mixes::show),
        route(M::GET, "/me/queue", listen, queue::get),
        route(M::PUT, "/me/queue", listen, queue::put),
        route(M::POST, "/me/queue", listen, queue::beacon),
        route(M::GET, "/folders", listen, folders::show),
        route(
            M::GET,
            "/folders/audiobooks",
            require_library(Library::Audiobooks),
            folders::audiobooks,
        ),
    ];
    routes.extend(lyrics_routes());
    routes.extend(activity());
    routes
}

fn activity() -> Vec<Route> {
    use Method as M;
    let listen = require_library(Library::Music);
    let change = contribute_in(Library::Music);
    vec![
        // Listening counts, for a listener too.
        route(M::POST, "/plays", listen, plays::record),
        route(M::PUT, "/me/now-playing", listen, now_playing::update),
        route(M::PUT, "/ratings/{kind}/{id}", change, user_data::rate),
        route(M::PUT, "/favorites/{kind}/{id}", change, user_data::favor),
        route(
            M::DELETE,
            "/favorites/{kind}/{id}",
            change,
            user_data::unfavor,
        ),
        route(M::PUT, "/disabled-tracks/{id}", change, user_data::disable),
        route(
            M::DELETE,
            "/disabled-tracks/{id}",
            change,
            user_data::enable,
        ),
    ]
}

fn lyrics_routes() -> Vec<Route> {
    use Method as M;
    let listen = require_library(Library::Music);
    let edit = Requirement::AdminIn(Library::Music);
    vec![
        route(
            M::GET,
            "/admin/lyrics/batch/counts",
            edit,
            lyrics::batch::counts,
        ),
        // An offline inventory can take longer than the ordinary API timeout on a network drive.
        route(M::GET, "/admin/lyrics/batch", edit, lyrics::batch::summary).stream(),
        route(M::POST, "/admin/lyrics/batch", edit, lyrics::batch::start),
        route(
            M::GET,
            "/admin/lyrics/batch/status",
            edit,
            lyrics::batch::status,
        ),
        route(M::DELETE, "/admin/lyrics/batch", edit, lyrics::batch::stop),
        route(M::GET, "/tracks/{id}/lyrics", listen, lyrics::show),
        route(M::POST, "/tracks/{id}/lyrics", listen, lyrics::fetch),
        route(M::POST, "/tracks/{id}/lyrics/preview", edit, preview),
        route(M::POST, "/tracks/{id}/lyrics/confirm", edit, confirm),
    ]
}

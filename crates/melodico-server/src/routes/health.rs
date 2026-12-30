//! Music library diagnostics require an administrator with access to music.

use axum::http::Method;
use melodico_core::access::Library;

use super::{Route, route};
use crate::admin::health;
use crate::auth::Requirement;

pub(super) fn routes() -> Vec<Route> {
    let music = Requirement::AdminIn(Library::Music);
    vec![
        route(
            Method::GET,
            "/admin/library/transfer",
            music,
            crate::admin::transfer::status,
        ),
        route(
            Method::POST,
            "/admin/library/transfer",
            music,
            crate::admin::transfer::control,
        ),
        route(
            Method::GET,
            "/admin/library/health/incomplete",
            music,
            crate::admin::incomplete::page,
        ),
        route(
            Method::POST,
            "/admin/library/health/incomplete/{id}/accept",
            music,
            crate::admin::incomplete::accept,
        ),
        route(Method::GET, "/admin/library/health", music, health::summary),
        route(
            Method::GET,
            "/admin/library/health/missing",
            music,
            health::missing,
        ),
        route(
            Method::GET,
            "/admin/library/health/unreadable",
            music,
            health::unreadable,
        ),
        route(
            Method::GET,
            "/admin/library/health/copies",
            music,
            health::copies,
        ),
        route(
            Method::GET,
            "/admin/library/health/copies/{id}",
            music,
            health::copy_files,
        ),
    ]
}

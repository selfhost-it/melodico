//! Every route of the API under `/api`, with what it requires of the user. A route is declared here
//! or nowhere: `tests.rs` fails when a route is added anywhere else, and a route of the table cannot
//! leave out its requirement. See docs/permissions.md.

use axum::Router;
use axum::handler::Handler;
use axum::http::Method;
use axum::middleware::from_fn_with_state;
use axum::routing::{MethodFilter, MethodRouter, on};
use melodico_core::access::{Library, Permission};

mod audiobooks;
mod health;
mod library;
mod playlists;

use crate::auth::{Requirement, contribute_in, guard, require, require_library};
use crate::library::{plays, scan};
use crate::{
    AppState, account, admin, ai, app_keys, connections, devices, events, home, images, info,
    login, oidc, openapi, password_resets, prefs, radio, search, settings, setup, users,
};

/// A route of the API.
pub struct Route {
    pub method: Method,
    /// The path under `/api`.
    pub path: &'static str,
    pub requirement: Requirement,
    /// A stream runs without the API timeout: it ends when the client leaves or the server stops.
    pub stream: bool,
    /// An upload takes a body up to [`melodico_media::images::playlist::UPLOAD_MAX`], not
    /// [`crate::BODY_LIMIT`], and runs without the API timeout.
    pub upload: bool,
    handler: MethodRouter<AppState>,
}

fn route<H, T>(method: Method, path: &'static str, requirement: Requirement, handler: H) -> Route
where
    H: Handler<T, AppState>,
    T: 'static,
{
    let filter = MethodFilter::try_from(method.clone()).expect("a method of the table");
    Route {
        method,
        path,
        requirement,
        stream: false,
        upload: false,
        handler: on(filter, handler),
    }
}

impl Route {
    fn stream(self) -> Route {
        Route {
            stream: true,
            ..self
        }
    }

    fn upload(self) -> Route {
        Route {
            upload: true,
            ..self
        }
    }
}

/// The routes of the API.
pub fn table() -> Vec<Route> {
    use Method as M;
    use Requirement::{Admin, Public, SignedIn};
    let apps = require(Permission::AppAccess);
    let scans = require(Permission::StartScan);
    let mut table = vec![
        route(M::GET, "/server/info", Public, info::server_info),
        route(M::GET, "/openapi.json", Public, openapi::schema),
        route(M::POST, "/auth/login", Public, login::login),
        // Without a session it only removes the cookie.
        route(M::POST, "/auth/logout", Public, login::logout),
        route(M::GET, "/auth/me", SignedIn, login::me),
        route(M::GET, "/auth/oidc/start", Public, oidc::start),
        route(M::GET, "/auth/oidc/callback", Public, oidc::callback),
        route(M::GET, "/setup/status", Public, setup::status),
        route(M::POST, "/setup/check", Public, setup::check),
        route(M::POST, "/setup/folders", Public, setup::browse::browse),
        route(M::POST, "/setup", Public, setup::create),
        route(
            M::GET,
            "/password-reset/{token}",
            Public,
            password_resets::show,
        ),
        route(
            M::POST,
            "/password-reset/{token}",
            Public,
            password_resets::complete,
        ),
        route(
            M::POST,
            "/admin/users/{id}/password-reset",
            Admin,
            password_resets::create,
        ),
        route(M::GET, "/library/scan", SignedIn, scan::status),
        route(M::POST, "/library/scan", scans, scan::scan),
        route(M::DELETE, "/library/scan", scans, scan::stop),
        route(M::GET, "/me/home", SignedIn, home::show),
        route(M::DELETE, "/me/plays", SignedIn, plays::clear),
        route(M::GET, "/me/prefs", SignedIn, prefs::get),
        route(M::PUT, "/me/prefs", SignedIn, prefs::put),
        route(M::PUT, "/me/profile", SignedIn, account::set_profile),
        route(M::PUT, "/me/password", SignedIn, account::set_password),
        route(M::GET, "/me/sessions", SignedIn, devices::mine),
        route(
            M::POST,
            "/me/sessions/revoke-others",
            SignedIn,
            devices::end_others,
        ),
        route(M::DELETE, "/me/sessions/{id}", SignedIn, devices::end),
        route(M::GET, "/me/app-keys", apps, app_keys::list),
        route(M::POST, "/me/app-keys", apps, app_keys::create),
        route(M::DELETE, "/me/app-keys/{id}", apps, app_keys::revoke),
        route(M::GET, "/events", SignedIn, events::stream).stream(),
        route(M::GET, "/search", SignedIn, search::search),
        route(
            M::GET,
            "/images/album/{id}",
            require_library(Library::Music),
            images::album,
        ),
        route(
            M::GET,
            "/images/artist/{id}",
            require_library(Library::Music),
            images::artist,
        ),
    ];
    table.extend(admin_user_routes());
    table.extend(admin_routes());
    table.extend(health::routes());
    table.extend(radio_routes());
    table.extend(audiobooks::routes());
    table.extend(library::routes().into_iter().chain(playlists::routes()));
    table
}

/// User and device management for admins.
fn admin_user_routes() -> Vec<Route> {
    use Method as M;
    use Requirement::Admin;
    vec![
        route(M::GET, "/admin/users", Admin, users::list),
        route(M::POST, "/admin/users", Admin, users::create::create),
        route(M::PATCH, "/admin/users/{id}", Admin, users::update),
        route(M::PUT, "/admin/users/{id}/email", Admin, users::email::set),
        route(
            M::DELETE,
            "/admin/users/{id}/oidc",
            Admin,
            users::oidc::unlink,
        ),
        route(M::DELETE, "/admin/users/{id}", Admin, users::delete),
        route(M::POST, "/admin/users/{id}/disable", Admin, users::disable),
        route(M::POST, "/admin/users/{id}/enable", Admin, users::enable),
        route(
            M::GET,
            "/admin/users/{id}/sessions",
            Admin,
            devices::of_user,
        ),
        route(
            M::POST,
            "/admin/users/{id}/logout-all",
            Admin,
            devices::logout_all,
        ),
        route(
            M::DELETE,
            "/admin/users/{id}/sessions/{session}",
            Admin,
            devices::end_of_user,
        ),
        route(
            M::DELETE,
            "/admin/users/{id}/app-keys/{key}",
            Admin,
            devices::revoke_key_of_user,
        ),
    ]
}

/// Settings, library, backup and export routes for admins.
fn admin_routes() -> Vec<Route> {
    use Method as M;
    use Requirement::Admin;
    vec![
        route(M::GET, "/admin/settings", Admin, settings::get),
        route(M::GET, "/admin/library/issues", Admin, admin::issues::list),
        route(
            M::POST,
            "/admin/library/issues/{id}",
            Admin,
            admin::issues::change,
        ),
        route(M::PUT, "/admin/settings", Admin, settings::put),
        route(
            M::POST,
            "/admin/library/transfer/preview",
            Admin,
            settings::preview::count,
        )
        .stream(),
        route(
            M::GET,
            "/admin/library/access",
            Admin,
            admin::library_access::list,
        ),
        route(
            M::POST,
            "/admin/library/access/{library}",
            Admin,
            admin::library_access::check,
        ),
        route(
            M::GET,
            "/admin/library/albums/{id}/comparison",
            Requirement::AdminIn(melodico_core::access::Library::Music),
            admin::resolution::compare,
        ),
        route(
            M::POST,
            "/admin/library/albums/{id}/comparison",
            Requirement::AdminIn(melodico_core::access::Library::Music),
            admin::resolution::apply,
        ),
        route(M::GET, "/admin/connections", Admin, connections::list),
        route(M::GET, "/admin/ai", Admin, ai::admin::get),
        route(
            M::PUT,
            "/admin/ai/costs/{provider}",
            Admin,
            ai::admin::costs,
        ),
        route(
            M::GET,
            "/admin/ai/models/{provider}",
            Admin,
            ai::admin::models,
        ),
        route(
            M::PUT,
            "/admin/ai/functions/{function}",
            Admin,
            ai::admin::assign,
        ),
        route(
            M::DELETE,
            "/admin/ai/functions/{function}",
            Admin,
            ai::admin::clear,
        ),
        route(M::POST, "/admin/backup", Admin, admin::backup),
        route(M::POST, "/admin/restore", Admin, crate::restore::start),
        route(M::POST, "/admin/export", Admin, admin::export),
        // The download of an export can take longer than the API timeout.
        route(M::GET, "/admin/export", Admin, admin::download).stream(),
        route(M::POST, "/admin/radio/catalog", Admin, admin::radio_catalog),
        route(
            M::GET,
            "/admin/radio/catalog",
            Admin,
            admin::radio_catalog_state,
        ),
        route(
            M::POST,
            "/admin/audiobooks/confirm-removal",
            Admin,
            admin::confirm_audiobook_removal,
        ),
        route(
            M::POST,
            "/admin/library/confirm-removal",
            Admin,
            admin::confirm_removal,
        ),
    ]
}

/// The routes of the radio.
fn radio_routes() -> Vec<Route> {
    use Method as M;
    use Requirement::Admin;
    let (listen, keep) = (
        require_library(Library::Radio),
        contribute_in(Library::Radio),
    );
    vec![
        route(
            M::GET,
            "/admin/radio/custom-stations",
            Admin,
            radio::custom::all,
        ),
        route(
            M::PUT,
            "/admin/radio/custom-stations/{id}",
            Admin,
            radio::custom::publish,
        ),
        route(M::GET, "/radio/overview", listen, radio::browse::overview),
        route(M::GET, "/radio/places", listen, radio::browse::places),
        route(M::GET, "/radio/stations", listen, radio::browse::stations),
        route(M::GET, "/radio/search", listen, radio::browse::search),
        route(M::GET, "/radio/surprise", listen, radio::browse::surprise),
        route(M::GET, "/radio/stations/{id}/logo", listen, radio::logo),
        route(
            M::GET,
            "/radio/custom-stations",
            listen,
            radio::custom::list,
        ),
        route(
            M::POST,
            "/radio/custom-stations",
            keep,
            radio::custom::create,
        ),
        route(
            M::POST,
            "/radio/custom-stations/test",
            keep,
            radio::custom::test,
        ),
        route(
            M::PUT,
            "/radio/custom-stations/{id}",
            keep,
            radio::custom::update,
        ),
        route(
            M::DELETE,
            "/radio/custom-stations/{id}",
            keep,
            radio::custom::delete,
        ),
        route(M::GET, "/radio/favorites", listen, radio::favorites::list),
        route(M::PUT, "/radio/favorites", keep, radio::favorites::reorder),
        route(M::PUT, "/radio/favorites/{id}", keep, radio::favorites::add),
        route(
            M::DELETE,
            "/radio/favorites/{id}",
            keep,
            radio::favorites::remove,
        ),
        route(M::GET, "/radio/history", listen, radio::favorites::recent),
        route(
            M::GET,
            "/radio/stations/{id}/stream",
            listen,
            radio::stream::play,
        )
        .stream(),
    ]
}

/// The routes of [`table`], each behind the guard of its requirement: those under the API timeout,
/// the streams and the uploads.
pub(crate) fn routers(state: &AppState) -> (Router, Router, Router) {
    let (mut api, mut streams, mut uploads) = (Router::new(), Router::new(), Router::new());
    let routes = table();
    crate::metrics::register_routes(&routes);
    for route in routes {
        let handler = route
            .handler
            .route_layer(from_fn_with_state(route.requirement, guard));
        if route.stream {
            streams = streams.route(route.path, handler);
        } else if route.upload {
            uploads = uploads.route(route.path, handler);
        } else {
            api = api.route(route.path, handler);
        }
    }
    (
        api.with_state(state.clone()),
        streams.with_state(state.clone()),
        uploads.with_state(state.clone()),
    )
}

#[cfg(test)]
mod tests;

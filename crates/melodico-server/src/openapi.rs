//! The `OpenAPI` 3.1 schema of the REST API, at `GET /api/openapi.json` and from
//! `melodico openapi`. Each route of the table has its `#[utoipa::path]`; `tests.rs` fails when a
//! route and the schema differ, or when the schema differs from `web/openapi.json`.

use axum::Json;
use utoipa::openapi::path::Operation;
use utoipa::openapi::{ContentBuilder, OpenApi as Document, Ref, RefOr, ResponseBuilder};
use utoipa::{Modify, OpenApi, ToSchema};

/// The body of every error: a stable `code` and a message for the logs (docs/permissions.md).
#[derive(ToSchema)]
#[allow(dead_code)]
struct Error {
    error: ErrorDetail,
}

#[derive(ToSchema)]
#[allow(dead_code)]
struct ErrorDetail {
    code: String,
    message: String,
}

/// Adds the error answer to every operation.
struct Errors;

impl Modify for Errors {
    fn modify(&self, openapi: &mut Document) {
        let content = ContentBuilder::new()
            .schema(Some(Ref::from_schema_name("Error")))
            .build();
        let error = ResponseBuilder::new()
            .description("An error: 4xx or 5xx, with its code")
            .content("application/json", content)
            .build();
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.put,
                &mut item.post,
                &mut item.delete,
                &mut item.patch,
            ];
            for operation in operations.into_iter().flatten() {
                let operation: &mut Operation = operation;
                let responses = &mut operation.responses.responses;
                responses.insert("default".to_owned(), RefOr::T(error.clone()));
            }
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "melodico",
        version = "1",
        description = "The REST API of melodico, under `/api`. The session cookie signs the user in; \
                       docs/permissions.md says what each route requires."
    ),
    paths(
        schema,
        crate::info::server_info,
        crate::settings::get,
        crate::settings::put,
        crate::settings::preview::count,
        crate::admin::transfer::status,
        crate::admin::transfer::control,
        crate::admin::library_access::list,
        crate::admin::library_access::check,
        crate::admin::issues::list,
        crate::admin::issues::change,
        crate::admin::recordings::review,
        crate::admin::recordings::apply,
        crate::admin::resolution::compare,
        crate::admin::resolution::apply,
        crate::admin::resolution::books::compare,
        crate::admin::resolution::books::apply,
        crate::library::visit::opened,
        crate::library::visit::started,
        crate::connections::list,
        crate::ai::admin::get,
        crate::ai::admin::costs,
        crate::ai::admin::models,
        crate::ai::admin::assign,
        crate::ai::admin::clear,
        crate::login::login,
        crate::login::logout,
        crate::login::me,
        crate::oidc::flow::start,
        crate::oidc::flow::callback,
        crate::setup::status,
        crate::setup::check,
        crate::setup::browse::browse,
        crate::setup::create,
        crate::password_resets::show,
        crate::password_resets::complete,
        crate::admin::backup,
        crate::restore::start,
        crate::admin::export,
        crate::admin::download,
        crate::admin::radio_catalog,
        crate::admin::radio_catalog_state,
        crate::admin::health::summary,
        crate::admin::health::missing,
        crate::admin::health::unreadable,
        crate::admin::health::copies,
        crate::admin::health::copy_files,
        crate::admin::incomplete::page,
        crate::admin::incomplete::accept,
        crate::admin::confirm_removal,
        crate::admin::confirm_audiobook_removal,
        crate::users::list,
        crate::users::create::create,
        crate::users::update,
        crate::users::email::set,
        crate::users::oidc::unlink,
        crate::users::delete,
        crate::users::disable,
        crate::users::enable,
        crate::devices::of_user,
        crate::devices::logout_all,
        crate::devices::end_of_user,
        crate::devices::revoke_key_of_user,
        crate::password_resets::create,
        crate::library::scan::status,
        crate::library::scan::scan,
        crate::library::scan::stop,
        crate::prefs::get,
        crate::prefs::put,
        crate::queue::get,
        crate::queue::put,
        crate::queue::beacon,
        crate::account::set_profile,
        crate::account::set_password,
        crate::devices::mine,
        crate::devices::end_others,
        crate::devices::end,
        crate::app_keys::list,
        crate::app_keys::create,
        crate::app_keys::revoke,
        crate::events::stream,
        crate::search::search,
        crate::radio::custom::all,
        crate::radio::custom::publish,
        crate::radio::logo,
        crate::radio::browse::overview,
        crate::radio::browse::places,
        crate::radio::browse::stations,
        crate::radio::browse::search,
        crate::radio::browse::surprise,
        crate::radio::custom::list,
        crate::radio::custom::create,
        crate::radio::custom::test,
        crate::radio::custom::update,
        crate::radio::custom::delete,
        crate::radio::favorites::list,
        crate::radio::favorites::reorder,
        crate::radio::favorites::add,
        crate::radio::favorites::remove,
        crate::radio::favorites::recent,
        crate::radio::stream::play,
        crate::audiobooks::list,
        crate::audiobooks::authors::list,
        crate::audiobooks::authors::similar,
        crate::audiobooks::authors::detail,
        crate::audiobooks::authors::edit,
        crate::audiobooks::authors::image::get,
        crate::audiobooks::authors::image::upload,
        crate::audiobooks::authors::image::remove,
        crate::audiobooks::detail,
        crate::audiobooks::download::book,
        crate::audiobooks::favorites::add,
        crate::audiobooks::favorites::remove,
        crate::audiobooks::ratings::set,
        crate::audiobooks::progress,
        crate::audiobooks::clear,
        crate::audiobooks::bookmarks::recent,
        crate::audiobooks::bookmarks::list,
        crate::audiobooks::bookmarks::create,
        crate::audiobooks::bookmarks::edit,
        crate::audiobooks::bookmarks::delete,
        crate::audiobooks::media::stream,
        crate::audiobooks::media::cover,
        crate::audiobooks::openlibrary::search,
        crate::audiobooks::openlibrary::authors::search,
        crate::audiobooks::openlibrary::authors::link,
        crate::audiobooks::openlibrary::authors::metadata,
        crate::audiobooks::openlibrary::preview::preview,
        crate::audiobooks::openlibrary::import::import,
        crate::audiobooks::openlibrary::import::undo,
        crate::audiobooks::openlibrary::images::cover,
        crate::library::albums::summary,
        crate::library::albums::list,
        crate::library::albums::show,
        crate::library::deezer::search,
        crate::library::deezer::preview::preview,
        crate::library::deezer::matching::matches,
        crate::library::deezer::import::import,
        crate::library::deezer::import::restore,
        crate::library::deezer::artist::search,
        crate::library::deezer::artist::image,
        crate::library::artists::list,
        crate::library::artists::show,
        crate::library::tracks::list,
        crate::library::tracks::count,
        crate::library::tracks::genres,
        crate::library::stream::stream,
        crate::library::lyrics::batch::counts,
        crate::library::lyrics::batch::summary,
        crate::library::lyrics::batch::status,
        crate::library::lyrics::batch::stop,
        crate::library::lyrics::batch::start,
        crate::library::lyrics::show,
        crate::library::lyrics::fetch,
        crate::library::lyrics::replace::preview,
        crate::library::lyrics::replace::confirm,
        crate::library::waveform::show,
        crate::library::download::track,
        crate::library::download::album,
        crate::library::folders::show,
        crate::library::folders::audiobooks,
        crate::library::plays::record,
        crate::library::plays::clear,
        crate::home::show,
        crate::mixes::list,
        crate::mixes::show,
        crate::library::now_playing::update,
        crate::library::user_data::rate,
        crate::library::user_data::favor,
        crate::library::user_data::unfavor,
        crate::library::user_data::disable,
        crate::library::user_data::enable,
        crate::images::album,
        crate::images::artist,
        crate::images::playlist,
        crate::images::deezer_album,
        crate::images::deezer_artist,
        crate::playlists::list,
        crate::playlists::create,
        crate::playlists::show,
        crate::playlists::unavailable,
        crate::playlists::played,
        crate::playlists::update,
        crate::playlists::delete,
        crate::playlists::copy,
        crate::playlists::tracks::add,
        crate::playlists::tracks::remove,
        crate::playlists::tracks::move_to,
        crate::playlists::covers::panel,
        crate::playlists::covers::upload,
        crate::playlists::covers::choose,
        crate::playlists::covers::delete,
        crate::playlists::covers::thumbnail,
        crate::playlists::ai_cover::prompt,
        crate::playlists::ai_cover::generate,
        crate::playlists::smart::artists,
        crate::playlists::smart::preview,
    ),
    // The schemas that only parameters use, which utoipa does not collect.
    components(schemas(
        Error,
        melodico_core::library::albums::AlbumSort,
        melodico_core::library::artists::ArtistSort,
        melodico_core::library::page::Direction,
        melodico_core::library::tracks::QualityClass,
        melodico_core::library::tracks::TrackSort,
        melodico_core::library::user_data::Kind,
        melodico_core::mixes::Kind,
        melodico_scanner::sync::issues::IssueState,
    )),
    modifiers(&Errors)
)]
struct Api;

/// The schema of the REST API.
pub fn document() -> Document {
    Api::openapi()
}

/// `GET /api/openapi.json`: the schema of the REST API.
#[utoipa::path(
    get,
    path = "/api/openapi.json",
    operation_id = "openapi",
    tag = "server",
    responses((status = 200, description = "The OpenAPI 3.1 schema", body = Object))
)]
pub(crate) async fn schema() -> Json<Document> {
    Json(document())
}

#[cfg(test)]
mod tests;

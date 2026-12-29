//! The REST API of the playlists: the playlists of the user and the shared ones, and what
//! their owner does with them. The queries live in `melodico_core::playlists`. See docs/playlists.md.

pub(crate) mod ai_cover;
pub mod collages;
pub(crate) mod covers;
pub(crate) mod smart;
pub(crate) mod tracks;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use melodico_core::access::Permission;
use melodico_core::events::Audience;
use melodico_core::playlists::smart::Definition;
use melodico_core::playlists::{self, Changed, Edit, Error, Playlist, Summary};
use serde::Deserialize;
use serde_json::json;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        match e {
            Error::Invalid(message) => {
                ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", message)
            }
            Error::Rules(problems) => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_rules",
                "the rules are not valid: see details",
            )
            .with_details(json!(problems)),
            Error::NotFound => ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such item"),
            Error::InUse => ApiError::new(
                StatusCode::CONFLICT,
                "in_use",
                "this cover is in use: choose another first",
            ),
            Error::NotOwner => ApiError::new(
                StatusCode::FORBIDDEN,
                "not_owner",
                "only the owner changes a playlist: save a copy",
            ),
            Error::Internal(cause) => ApiError::internal(cause),
        }
    }
}

/// Tells the open views of the owner, and of everyone when the playlist is or was shared, that the
/// playlist changed: `playlist.changed` with its id.
pub(crate) fn changed(state: &AppState, user: &CurrentUser, change: Changed) {
    let audience = if change.shared {
        Audience::All
    } else {
        Audience::User(user.user_id)
    };
    let data = json!({ "id": change.id });
    state.events.publish("playlist.changed", audience, &data);
}

/// A new playlist of `user`, not shared: its page, and the event.
async fn created(
    state: &AppState,
    user: &CurrentUser,
    id: i64,
) -> Result<(StatusCode, Json<Playlist>), ApiError> {
    let shared = false;
    changed(state, user, Changed { id, shared });
    let page = playlists::show(&state.db, user.user_id, id).await?;
    Ok((StatusCode::CREATED, Json(page)))
}

/// The body of a new playlist.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = NewPlaylist)]
#[serde(deny_unknown_fields)]
pub(crate) struct New {
    name: String,
    #[serde(default)]
    description: String,
    /// The rules of a smart playlist; none for a manual one.
    #[serde(default)]
    smart: Option<Definition>,
}

/// The tracks of a smart playlist to show: those from `offset`, at most `limit` (1 to 500,
/// default 100). A manual playlist has all its tracks.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Window {
    #[serde(default)]
    offset: i64,
    #[serde(default = "page")]
    limit: i64,
    /// Draws the tracks at random from the whole smart playlist, for "Shuffle", without those the
    /// user disabled; `offset` does not count.
    #[serde(default)]
    random: bool,
}

fn page() -> i64 {
    playlists::PAGE
}

/// `GET /api/playlists`: the playlists of the user and those shared by others, the last changed
/// first.
#[utoipa::path(
    get,
    path = "/api/playlists",
    operation_id = "playlists_list",
    tag = "playlists",
    responses((status = 200, description = "OK", body = Vec<Summary>))
)]
pub(crate) async fn list(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<Vec<Summary>>, ApiError> {
    Ok(Json(playlists::list(&state.db, user.user_id).await?))
}

/// Record a start of this playlist by the signed-in listener.
#[utoipa::path(
    post,
    path = "/api/playlists/{id}/played",
    operation_id = "playlists_played",
    tag = "playlists",
    params(("id" = i64, Path)),
    responses(
        (status = 204, description = "Last play recorded"),
        (status = 401, description = "Sign-in required"),
        (status = 404, description = "No such visible playlist")
    )
)]
pub(crate) async fn played(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    if !playlists::played(&state.db, user.user_id, id).await? {
        return Err(Error::NotFound.into());
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/playlists/{id}`: a playlist with its tracks in order; a smart playlist is computed
/// now, a page at a time.
#[utoipa::path(
    get,
    path = "/api/playlists/{id}",
    operation_id = "playlists_show",
    tag = "playlists",
    params(("id" = i64, Path), Window),
    responses((status = 200, description = "OK", body = Playlist))
)]
pub(crate) async fn show(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(window): Query<Window>,
) -> Result<Json<Playlist>, ApiError> {
    if window.offset < 0 || !(1..=500).contains(&window.limit) {
        return Err(Error::Invalid("offset is 0 or more, limit goes from 1 to 500").into());
    }
    let (offset, limit) = ((!window.random).then_some(window.offset), window.limit);
    Ok(Json(
        playlists::page(&state.db, user.user_id, id, offset, limit).await?,
    ))
}

/// `POST /api/playlists`: a new playlist of the user: manual and empty, or smart with its rules
/// (`invalid_rules` with their problems).
#[utoipa::path(
    post,
    path = "/api/playlists",
    operation_id = "playlists_create",
    tag = "playlists",
    request_body = New,
    responses((status = 201, description = "Created", body = Playlist))
)]
pub(crate) async fn create(
    user: CurrentUser,
    State(state): State<AppState>,
    Json(new): Json<New>,
) -> Result<(StatusCode, Json<Playlist>), ApiError> {
    let (db, owner, name, about) = (&state.db, user.user_id, &new.name, &new.description);
    let id = match &new.smart {
        Some(rules) => playlists::smart::create(db, owner, name, about, rules).await?,
        None => playlists::create(db, owner, name, about).await?,
    };
    if new.smart.is_some() {
        state.collages.schedule(id);
    }
    created(&state, &user, id).await
}

/// `PATCH /api/playlists/{id}`: the name, description, sharing or rules (of a smart playlist) of a
/// playlist of the user. Sharing, or no longer, needs the permission `share_playlists`.
#[utoipa::path(
    patch,
    path = "/api/playlists/{id}",
    operation_id = "playlists_update",
    tag = "playlists",
    params(("id" = i64, Path)),
    request_body = Edit,
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn update(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(edit): Json<Edit>,
) -> Result<StatusCode, ApiError> {
    let share = Permission::SharePlaylists;
    if edit.shared.is_some() && !user.access.permissions.contains(share) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "forbidden_permission",
            format!("this needs the permission {}", share.as_str()),
        ));
    }
    let change = playlists::update(&state.db, user.user_id, id, &edit).await?;
    if edit.smart.is_some() {
        state.collages.schedule(id);
    }
    changed(&state, &user, change);
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/playlists/{id}`: deletes a playlist of the user.
#[utoipa::path(
    delete,
    path = "/api/playlists/{id}",
    operation_id = "playlists_delete",
    tag = "playlists",
    params(("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn delete(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let change = playlists::delete(&state.db, user.user_id, id).await?;
    state.collages.schedule(id);
    changed(&state, &user, change);
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/playlists/{id}/copy`: "Salva una copia", a playlist of the user with the tracks of
/// one the user sees.
#[utoipa::path(
    post,
    path = "/api/playlists/{id}/copy",
    operation_id = "playlists_copy",
    tag = "playlists",
    params(("id" = i64, Path)),
    responses((status = 201, description = "Created", body = Playlist))
)]
pub(crate) async fn copy(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<(StatusCode, Json<Playlist>), ApiError> {
    let copy = playlists::copy(&state.db, user.user_id, id).await?;
    state.collages.schedule(copy);
    created(&state, &user, copy).await
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct MissingWindow {
    #[serde(default)]
    offset: i64,
    #[serde(default = "page")]
    limit: i64,
}

/// Unavailable positions in an owned manual playlist, in current order.
#[utoipa::path(
    get, path = "/api/playlists/{id}/unavailable", operation_id = "playlists_unavailable",
    tag = "playlists", params(("id" = i64, Path), MissingWindow),
    responses((status = 200, body = Vec<playlists::Entry>),
              (status = 403, description = "Not the owner of the shared playlist"),
              (status = 404, description = "No such visible playlist"))
)]
pub(crate) async fn unavailable(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(window): Query<MissingWindow>,
) -> Result<Json<Vec<playlists::Entry>>, ApiError> {
    Ok(Json(
        playlists::unavailable(&state.db, user.user_id, id, window.offset, window.limit).await?,
    ))
}

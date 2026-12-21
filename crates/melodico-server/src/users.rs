//! The Users page of the admins: `/api/admin/users` lists the users, creates them (`create`),
//! changes their rights and email (`email`), disables, enables and deletes them. The sessions, the logout from every device and the links for
//! a new password are in `devices` and `password_resets`. See docs/auth.md, "Users".

use std::time::Instant;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::access::{Libraries, Overrides, Permission, Quality, Role};
use melodico_core::events::Audience;
use melodico_core::library::tracks::{self, Track};
use melodico_core::now_playing::Entry;
use melodico_core::users::admin::{self, Error, Listed, RightsPatch};
use serde::Serialize;
use serde_json::json;

use crate::AppState;
use crate::auth::RequireAdmin;
use crate::error::ApiError;
use crate::session::now;

pub(crate) mod create;
pub(crate) mod email;
pub(crate) mod oidc;

/// A user seen this recently, in seconds, is "Connessa ora"; sessions record a use every minute.
pub(crate) const ONLINE_FOR: i64 = 5 * 60;

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        match e {
            Error::NotFound => ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such user"),
            Error::LastAdmin => ApiError::new(
                StatusCode::CONFLICT,
                "last_admin",
                "the last enabled admin keeps the role, stays enabled and is not deleted",
            ),
            Error::Internal(cause) => ApiError::internal(cause),
        }
    }
}

/// The users and what each library holds.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct UserList {
    users: Vec<UserView>,
    libraries: LibraryCounts,
    /// The tracks that play now (`now_playing` of the users), as the admin sees them: "Connessi ora".
    playing: Vec<Track>,
}

/// What each library holds: "156 brani", "10 libri", the stations.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct LibraryCounts {
    tracks: i64,
    audiobooks: i64,
    stations: i64,
}

/// A user as the Users page shows it.
#[derive(Serialize, utoipa::ToSchema)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts of the JSON of the API, not a state"
)]
pub(crate) struct UserView {
    id: i64,
    username: String,
    display_name: String,
    /// Null: "nessuna email".
    email: Option<String>,
    role: Role,
    /// The permissions that differ from those of the role.
    #[schema(inline)]
    overrides: Overrides,
    /// The permissions of the role with the overrides.
    permissions: Vec<Permission>,
    libraries: Libraries,
    max_quality: Quality,
    disabled: bool,
    /// Signs in through OIDC.
    oidc: bool,
    /// When the account was linked, in Unix seconds. Null for older links and unlinked accounts.
    #[schema(required = true)]
    oidc_linked_at: Option<i64>,
    /// Has a password of melodico: the admin can send a link for a new one.
    local_password: bool,
    /// Unix seconds: "Dal 3 gennaio 2025".
    created_at: i64,
    /// The last use of a session or an app key, in Unix seconds: "Ultimo accesso ieri, 22:14".
    last_seen_at: Option<i64>,
    /// Seen in the last five minutes, or playing: "Connessa ora".
    online: bool,
    plays: i64,
    /// The playlists the user shares: they go for everyone when the user is deleted.
    shared_playlists: i64,
    /// What the user plays now, on each device.
    now_playing: Vec<Entry>,
}

/// `GET /api/admin/users`: every user, by display name, and what each library holds.
#[utoipa::path(
    get,
    path = "/api/admin/users",
    operation_id = "users_list",
    tag = "admin",
    responses((status = 200, description = "OK", body = UserList))
)]
pub(crate) async fn list(
    RequireAdmin(me): RequireAdmin,
    State(state): State<AppState>,
) -> Result<Json<UserList>, ApiError> {
    let (users, counts) = (
        admin::list(&state.db).await?,
        admin::counts(&state.db).await?,
    );
    let playing = state.now_playing.list(Instant::now());
    let ids: Vec<i64> = playing.iter().map(|entry| entry.track_id).collect();
    let mut tracks: Vec<Track> = tracks::by_ids(&state.db, me.user_id, &ids)
        .await?
        .into_values()
        .collect();
    tracks.sort_by_key(|track| track.id);
    let now = now();
    let users = users
        .into_iter()
        .map(|user| {
            let now_playing: Vec<Entry> = playing
                .iter()
                .filter(|entry| entry.user_id == user.id)
                .cloned()
                .collect();
            view(user, now_playing, now)
        })
        .collect();
    Ok(Json(UserList {
        users,
        libraries: LibraryCounts {
            tracks: counts.tracks,
            audiobooks: counts.audiobooks,
            stations: counts.stations,
        },
        playing: tracks,
    }))
}

fn view(user: Listed, now_playing: Vec<Entry>, now: i64) -> UserView {
    let online = !now_playing.is_empty()
        || user
            .last_seen_at
            .is_some_and(|seen| now - seen < ONLINE_FOR);
    let access = user.rights.access();
    UserView {
        id: user.id,
        username: user.username,
        display_name: user.display_name,
        email: user.email,
        role: user.rights.role,
        overrides: user.rights.overrides,
        permissions: access.permissions.iter().collect(),
        libraries: user.rights.libraries,
        max_quality: user.rights.max_quality,
        disabled: user.disabled,
        oidc: user.oidc,
        oidc_linked_at: user.oidc_linked_at,
        local_password: user.local_password,
        created_at: user.created_at,
        last_seen_at: user.last_seen_at,
        online,
        plays: user.plays,
        shared_playlists: user.shared_playlists,
        now_playing,
    }
}

/// `PATCH /api/admin/users/{id}`: the role, the overrides, the libraries and the maximum quality.
/// They apply at the next request of the user. 409 `own_account` for a change of one's own role,
/// `last_admin` for the last enabled admin.
#[utoipa::path(
    patch,
    path = "/api/admin/users/{id}",
    operation_id = "users_update",
    tag = "admin",
    params(("id" = i64, Path)),
    request_body = RightsPatch,
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn update(
    RequireAdmin(me): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(mut patch): Json<RightsPatch>,
) -> Result<StatusCode, ApiError> {
    if id == me.user_id
        && let Some(role) = patch.role.take()
        && role != admin::rights(&state.db, id).await?.role
    {
        return Err(own_account("an admin cannot change their own role"));
    }
    // Only the fields of the patch are written: a concurrent change of another one stays.
    admin::update_rights(&state.db, id, &patch).await?;
    // The open event streams of the user go on with the new rights and tell them (`rights.changed`).
    state.signouts.sign_out(id);
    tracing::info!(user = id, admin = me.user_id, "rights changed by an admin");
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/admin/users/{id}/disable`: the user can no longer sign in, and its sessions end.
/// 409 `own_account` for oneself, `last_admin` for the last enabled admin.
#[utoipa::path(
    post,
    path = "/api/admin/users/{id}/disable",
    operation_id = "users_disable",
    tag = "admin",
    params(("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn disable(
    RequireAdmin(me): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    if id == me.user_id {
        return Err(own_account("an admin cannot disable their own account"));
    }
    admin::set_disabled(&state.db, id, true).await?;
    state.signouts.sign_out(id);
    tracing::info!(user = id, admin = me.user_id, "user disabled by an admin");
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/admin/users/{id}/enable`: the user can sign in again.
#[utoipa::path(
    post,
    path = "/api/admin/users/{id}/enable",
    operation_id = "users_enable",
    tag = "admin",
    params(("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn enable(
    RequireAdmin(me): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    admin::set_disabled(&state.db, id, false).await?;
    tracing::info!(user = id, admin = me.user_id, "user enabled by an admin");
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/admin/users/{id}`: the user goes, with its ratings, favorites, plays and playlists;
/// its shared playlists go for everyone. The page asks for a confirmation first. 409 `own_account`
/// for oneself, `last_admin` for the last enabled admin.
#[utoipa::path(
    delete,
    path = "/api/admin/users/{id}",
    operation_id = "users_delete",
    tag = "admin",
    params(("id" = i64, Path)),
    responses((status = 204, description = "Done"))
)]
pub(crate) async fn delete(
    RequireAdmin(me): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    if id == me.user_id {
        return Err(own_account("an admin cannot delete their own account"));
    }
    for playlist in admin::delete(&state.db, id).await? {
        // Its cover goes, and those who saw it shared hear that it is gone.
        state.collages.schedule(playlist.id);
        if playlist.shared {
            let data = json!({ "id": playlist.id });
            state
                .events
                .publish("playlist.changed", Audience::All, &data);
        }
    }
    state.signouts.sign_out(id);
    state.now_playing.remove_user(id);
    tracing::info!(user = id, admin = me.user_id, "user deleted by an admin");
    Ok(StatusCode::NO_CONTENT)
}

fn own_account(message: &'static str) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, "own_account", message)
}

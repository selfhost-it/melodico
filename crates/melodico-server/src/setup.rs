//! The first admin: `GET /api/setup/status`, `POST /api/setup/check` and `POST /api/setup` with the
//! one-time setup code that the log shows at start while there is no admin. See docs/auth.md, "First
//! start".

pub(crate) mod browse;

use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use melodico_core::config::InitialAdmin;
use melodico_core::db::Db;
use melodico_core::password::{self, Weak};
use melodico_core::setup::{self, digest};
use melodico_core::users::{self, NewUser};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::client::ClientIp;
use crate::error::ApiError;
use crate::info::admin::{Folder, folder};
use crate::limits::Limits;
use crate::login::open_session;

/// The key of the setup code in its limits: every attempt counts against the same code.
const KEY: &str = "setup code";

/// The setup code of this start, while it waits for the first admin: only its digest. The default
/// waits for nothing. Clones share it.
#[derive(Clone, Default)]
pub struct Setup {
    code: Arc<Mutex<Option<String>>>,
    limits: Limits,
}

impl Setup {
    /// Waiting for the first admin, who must give `code`.
    pub fn with_code(code: &str) -> Self {
        Setup {
            code: Arc::new(Mutex::new(Some(digest(code)))),
            limits: Limits::default(),
        }
    }

    /// True while the code waits for the first admin.
    pub fn needed(&self) -> bool {
        self.lock().is_some()
    }

    fn matches(&self, digest: &str) -> bool {
        self.lock().as_deref() == Some(digest)
    }

    /// Ends the code if it is `digest`: true for the one request that ends it.
    fn take(&self, digest: &str) -> bool {
        let mut code = self.lock();
        let taken = code.as_deref() == Some(digest);
        if taken {
            *code = None;
        }
        taken
    }

    /// Gives the code back after a setup that failed.
    fn restore(&self, digest: String) {
        *self.lock() = Some(digest);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.code.lock().expect("no panic holds the lock")
    }
}

/// What the start decides: with `initial_admin`, its admin if the user does not exist; then, if
/// no admin can sign in (none, or all disabled), a new setup code, written in the log.
pub async fn first_start(db: &Db, preset: Option<&InitialAdmin>) -> Result<Setup, String> {
    if let Some(preset) = preset {
        setup::preset_admin(db, preset).await?;
    }
    if users::admin_exists(db)
        .await
        .map_err(|e| format!("database: {e}"))?
    {
        return Ok(Setup::default());
    }
    let code = setup::new_code();
    tracing::warn!(
        "\n\n    No admin yet. Setup code: {code}\n    \
         Open melodico in a browser and create the first admin with this code.\n    \
         It works once; every start without an admin writes a new one.\n"
    );
    Ok(Setup::with_code(&code))
}

/// The body of a setup.
#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct NewAdmin {
    code: String,
    username: String,
    password: String,
}

/// `GET /api/setup/status`: `{"needs_setup": true}` while the setup code waits for the first admin;
/// once the setup is done, 409 `setup_done`, as `POST /api/setup`.
#[utoipa::path(
    get,
    path = "/api/setup/status",
    operation_id = "setup_status",
    tag = "auth",
    responses((status = 200, description = "OK", body = SetupStatus))
)]
pub(crate) async fn status(State(state): State<AppState>) -> Result<Json<SetupStatus>, ApiError> {
    if !state.setup.needed() {
        return Err(done());
    }
    Ok(Json(SetupStatus { needs_setup: true }))
}

/// The answer of `GET /api/setup/status`.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct SetupStatus {
    /// Always true: once the setup is done the answer is 409 `setup_done`.
    needs_setup: bool,
}

/// The body of a check of the setup code.
#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct SetupCode {
    code: String,
}

/// The folders of the configuration, as the setup shows them.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct SetupFolders {
    /// `music_dir`, null when it is not configured.
    music_dir: Option<Folder>,
    /// `audiobooks_dir`, null when it is not configured.
    audiobooks_dir: Option<Folder>,
}

/// `POST /api/setup/check`: checks the setup code without ending it. The right code gives the
/// folders of the configuration; a wrong one is 401 `invalid_setup_code` with the limits of
/// `POST /api/setup`; once the setup is done, 409 `setup_done`.
#[utoipa::path(
    post,
    path = "/api/setup/check",
    operation_id = "setup_check",
    tag = "auth",
    request_body = SetupCode,
    responses((status = 200, description = "The right code", body = SetupFolders))
)]
pub(crate) async fn check(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(body): Json<SetupCode>,
) -> Result<Response, ApiError> {
    if let Err(refused) = verify(&state.setup, ip, &body.code).await {
        return Ok(refused);
    }
    let (music, audiobooks) = (state.music_dir.clone(), state.audiobooks_dir.clone());
    let folders = tokio::task::spawn_blocking(move || SetupFolders {
        music_dir: music.as_deref().map(folder),
        audiobooks_dir: audiobooks.as_deref().map(folder),
    })
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(folders).into_response())
}

/// Checks `code` within the limits: its digest, or the answer that refuses it. The right code
/// clears the failures.
async fn verify(setup: &Setup, ip: IpAddr, code: &str) -> Result<String, Response> {
    if !setup.needed() {
        return Err(done().into_response());
    }
    setup.limits.admit("setup", ip, KEY).await?;
    let digest = digest(code);
    if !setup.matches(&digest) {
        tracing::warn!(client_ip = %ip, "setup failed: wrong setup code");
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "invalid_setup_code",
            "wrong setup code",
        )
        .into_response());
    }
    setup.limits.succeeded(ip, KEY);
    Ok(digest)
}

/// `POST /api/setup`: with the right code, creates the first admin, ends the code and signs the
/// admin in, as a sign-in does. A wrong code is 401 `invalid_setup_code` and counts towards the
/// limits of a sign-in; once the setup is done, 409 `setup_done`.
#[utoipa::path(
    post,
    path = "/api/setup",
    operation_id = "setup_create",
    tag = "auth",
    request_body = NewAdmin,
    responses((status = 200, description = "The first admin, signed in", body = crate::login::Me))
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(admin): Json<NewAdmin>,
) -> Result<Response, ApiError> {
    let setup = &state.setup;
    let digest = match verify(setup, ip, &admin.code).await {
        Ok(digest) => digest,
        Err(refused) => return Ok(refused),
    };
    let username = admin.username.trim();
    if username.is_empty() {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_username",
            "the username is empty",
        ));
    }
    password::check(&admin.password, username).map_err(weak_password)?;
    let taken = users::credentials(&state.db, username)
        .await
        .map_err(ApiError::internal)?;
    if taken.is_some() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "username_taken",
            "this username is taken",
        ));
    }
    let hash = password::hash_blocking(admin.password).await;
    if !setup.take(&digest) {
        return Err(done());
    }
    let user = NewUser {
        username,
        display_name: username,
        role: "admin",
        password_hash: Some(&hash),
    };
    let user_id = match users::create(&state.db, user).await {
        Ok(id) => id,
        Err(e) => {
            setup.restore(digest);
            return Err(ApiError::internal(e));
        }
    };
    tracing::info!(user = user_id, client_ip = %ip, "first admin created with the setup code");
    open_session(&state, user_id, ip, &headers, false).await
}

fn done() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "setup_done",
        "melodico already has an admin",
    )
}

/// The 422 `weak_password` of a new password that breaks a rule.
pub(crate) fn weak_password(weak: Weak) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "weak_password",
        weak.to_string(),
    )
}

//! The `melodico` server: routes, middleware, logs, health check and clean shutdown.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::middleware::from_fn_with_state;
use axum::routing::get;
use axum::{Json, Router};
use melodico_core::crypto::MasterKey;
use melodico_core::db::Db;
use melodico_core::events::Events;
use melodico_core::jobs::{JobFn, Jobs};
use melodico_core::now_playing::NowPlaying;
use melodico_core::{backup, export};
use melodico_media::images::Images;
use melodico_media::images::playlist::UPLOAD_MAX;
use melodico_media::logo::Logos;
use melodico_media::radio::Streams;
use melodico_media::transcode::Transcoder;
use melodico_providers::deezer::Archive;
use melodico_providers::radio_browser::{Clicks, catalog};
use serde_json::{Value, json};
use session::authenticate;
use tokio_util::sync::CancellationToken;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;

pub use admin::library_access::AccessChecks;
pub use serve::{HEADER_TIMEOUT, MAX_CONNECTIONS, serve};

mod account;
mod admin;
pub mod ai;
pub mod app_auth;
mod app_keys;
mod audiobooks;
pub mod auth;
pub mod client;
mod connections;
mod devices;
pub mod error;
mod events;
mod healthcheck;
mod home;
mod images;
mod info;
mod layers;
mod library;
pub mod limits;
mod links;
pub mod logging;
mod login;
pub mod metrics;
mod mixes;
pub mod oidc;
pub mod openapi;
mod password_resets;
mod playlists;
mod prefs;
mod queue;
mod radio;
pub mod restore;
pub mod routes;
mod search;
mod security;
mod serve;
pub mod session;
mod settings;
pub mod setup;
mod site;
mod spa;
pub mod subsonic;
mod users;

pub use healthcheck::healthcheck;
pub use library::lyrics::LyricsService;
pub use playlists::collages::Collages;
pub use session::Signouts;
pub use site::Site;

/// How long requests in flight may run once shutdown starts: under 10 s, so the whole shutdown
/// (requests, then jobs and the database) ends before `docker stop` and systemd send SIGKILL.
pub const GRACE: Duration = Duration::from_secs(8);
/// How long an API request may run.
pub const API_TIMEOUT: Duration = Duration::from_secs(30);
/// The largest request body.
pub const BODY_LIMIT: usize = 1 << 20;

/// What the handlers share.
#[derive(Clone)]
pub struct AppState {
    /// The database.
    pub db: Db,
    /// The events for the connected clients.
    pub events: Events,
    /// Cancelled when the shutdown starts: the event streams end, so they do not hold it up.
    pub stopping: CancellationToken,
    /// The site: public URL, trusted proxies, home networks.
    pub site: Arc<Site>,
    /// The background jobs.
    pub jobs: Jobs,
    /// The data folder: backups, exports.
    pub data_dir: PathBuf,
    /// Snapshot applied when this process started.
    pub restored_from: Option<String>,
    /// The music folder shown in Library management, if configured.
    pub music_dir: Option<PathBuf>,
    /// Per-library diagnostics and explicit write probes.
    pub media_access: Arc<AccessChecks>,
    /// Optional mirror of the library, for song lyrics.
    pub lyrics_dir: Option<PathBuf>,
    /// The audiobooks folder, if configured: the settings show it.
    pub audiobooks_dir: Option<PathBuf>,
    /// The ffmpeg of the configuration, which the settings show.
    pub ffmpeg_path: PathBuf,
    pub lyrics: LyricsService,
    /// Serialize waveform calculations independently of stream slots.
    pub waveforms: Arc<tokio::sync::Mutex<()>>,
    /// The address of the metrics, when they are on.
    pub metrics: Option<SocketAddr>,
    /// The images of the library, resized and cached.
    pub images: Arc<Images>,
    /// Makes the collages of the playlists in the background.
    pub collages: Collages,
    /// Ends the event streams of a user who signs out.
    pub signouts: Signouts,
    /// The failed sign-ins of the last minutes.
    pub limits: limits::Limits,
    /// The failed uses of the links to a new password.
    pub links: limits::Limits,
    /// The failed sign-ins of the apps, apart from those of the web app.
    pub app_limits: limits::Limits,
    /// The setup code, while melodico waits for its first admin.
    pub setup: setup::Setup,
    /// The logos of the radio stations.
    pub logos: Arc<Logos>,
    /// Sign-in through an OIDC provider, if configured.
    pub oidc: oidc::Oidc,
    /// Encrypts the stored secrets: the keys of the apps.
    pub master_key: Arc<MasterKey>,
    /// The streams of the radio stations.
    pub streams: Arc<Streams>,
    /// The clicks on radio stations, counted on radio-browser.
    pub clicks: Arc<Clicks>,
    /// Transcodes tracks, if ffmpeg is there: without it tracks play as their original files.
    pub transcoder: Option<Arc<Transcoder>>,
    /// What the file watcher of the music folder does: the settings show it.
    pub watcher: melodico_scanner::watch::Status,
    /// Who plays what now.
    pub now_playing: NowPlaying,
    /// The Deezer client and its archive in `data_dir/deezer`.
    pub deezer: Archive,
    pub openlibrary: melodico_providers::openlibrary::Archive,
    /// The AI providers the environment configures.
    pub ai: ai::Ai,
}

/// The work of each kind of job; scans walk `music_dir`, the radio catalog asks `radio_browser`
/// or the servers of the DNS.
pub fn job_kinds(
    db: &Db,
    events: &Events,
    data_dir: &Path,
    music_dir: Option<&Path>,
    radio_browser: Option<Vec<url::Url>>,
    restart: restore::Restart,
) -> Vec<(&'static str, JobFn)> {
    job_kinds_with_audiobooks(
        db,
        events,
        data_dir,
        music_dir,
        None,
        radio_browser,
        restart,
    )
}

/// Registers the full scan with the optional audiobook root and its configured metadata probe.
pub fn job_kinds_with_audiobooks(
    db: &Db,
    events: &Events,
    data_dir: &Path,
    music_dir: Option<&Path>,
    books: Option<(PathBuf, PathBuf)>,
    radio_browser: Option<Vec<url::Url>>,
    restart: restore::Restart,
) -> Vec<(&'static str, JobFn)> {
    let music_dir = music_dir.map(Path::to_path_buf);
    vec![
        (
            admin::transfer::KIND,
            admin::transfer::job(
                db.clone(),
                music_dir.clone(),
                books.as_ref().map(|(root, _)| root.clone()),
                data_dir,
            ),
        ),
        (
            melodico_scanner::KIND,
            melodico_scanner::job::with_storage(
                db.clone(),
                events.clone(),
                music_dir,
                books,
                Some(data_dir),
            ),
        ),
        ("restore", restart.job(db.clone(), data_dir)),
        ("backup", backup::job(db.clone(), data_dir)),
        ("export", export::job(db.clone(), data_dir)),
        (
            "radio_catalog",
            catalog::job(db.clone(), data_dir, radio_browser),
        ),
    ]
}

/// The app: the routes of `routes::table`, signed in by the session middleware, and the API of the
/// apps, signed in by their keys.
pub fn app(state: AppState) -> Router {
    let signed_in = from_fn_with_state(state.clone(), authenticate);
    let (api, streams, uploads) = routes::routers(&state);
    let rest = subsonic::router(&state);
    router(
        api.layer(signed_in.clone()),
        streams.layer(signed_in.clone()),
        uploads.layer(signed_in),
        rest,
        state.site,
    )
}

/// The timeout of an API request. 504, not 408: a 408 tells the client it was slow, and browsers
/// send the request again.
pub(crate) fn api_timeout() -> TimeoutLayer {
    TimeoutLayer::with_status_code(StatusCode::GATEWAY_TIMEOUT, API_TIMEOUT)
}

/// The app with `api` as its REST routes under `/api`, and `streams` beside them without the
/// API timeout: streams end when the client leaves or the server stops. `uploads`, also under
/// `/api`, take bodies up to [`UPLOAD_MAX`] instead of [`BODY_LIMIT`], without the API timeout. `rest` holds the routes of
/// the apps at `/rest`, with their own timeouts and without the CSRF check. `site` tells which proxies to trust and where the
/// pages of the site come from. Every other path belongs to the web app.
pub fn router(
    api: Router,
    streams: Router,
    uploads: Router,
    rest: Router,
    site: Arc<Site>,
) -> Router {
    let uploads = uploads
        .layer(DefaultBodyLimit::max(UPLOAD_MAX))
        .layer(RequestBodyLimitLayer::new(UPLOAD_MAX));
    let api = api
        .layer(api_timeout())
        .merge(streams)
        .layer(RequestBodyLimitLayer::new(BODY_LIMIT))
        .merge(uploads)
        .layer(from_fn_with_state(site.clone(), security::same_origin));
    let routes = Router::new()
        .route("/healthz", get(healthz))
        .merge(rest)
        .fallback(spa::serve)
        .layer(RequestBodyLimitLayer::new(BODY_LIMIT))
        .nest("/api", api);
    layers::wrap(routes, site)
}

async fn healthz() -> Json<Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

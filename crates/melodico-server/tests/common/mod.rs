//! Harness of the integration tests: the app on a random port with a temporary data directory, its
//! database and jobs, and an HTTP client with a cookie store. [`TestApp::user`] creates a user with
//! a session and its client. A music library joins it when the app has it.

#![allow(dead_code, reason = "each test crate uses part of the harness")]

pub mod http;
pub mod idp;
mod launch;
pub mod library;
pub mod schema;
pub mod sse;
pub mod subsonic;

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use melodico_core::crypto::MasterKey;
use melodico_core::db::Db;
use melodico_core::events::Events;
use melodico_core::jobs::Jobs;
use melodico_core::now_playing::NowPlaying;
use melodico_core::sessions::{self, NewSession};
use melodico_core::users::{self, NewUser};
use melodico_media::images::Images;
use melodico_media::logo::Logos;
use melodico_media::radio::Streams;
use melodico_providers::deezer::{Archive, Deezer};
use melodico_providers::radio_browser::Clicks;
use melodico_server::ai::Ai;
use melodico_server::limits::Limits;
use melodico_server::oidc::Oidc;
use melodico_server::setup::Setup;
use melodico_server::{AppState, Collages, Signouts, Site};
use reqwest::cookie::Jar;
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

pub use launch::Launch;
use launch::{no_radio, transcoder};

/// A running app. Stop it with [`TestApp::stop`]; dropping it also removes its files.
pub struct TestApp {
    /// `http://127.0.0.1:<port>`.
    pub base: String,
    /// Keeps the cookies the app sets, as a browser does.
    pub client: reqwest::Client,
    /// The events the app sends to its clients.
    pub events: Events,
    pub db: Db,
    pub jobs: Jobs,
    /// The limits on failed sign-ins the app applies.
    pub limits: Limits,
    /// The limits on failed uses of links the app applies.
    pub links: Limits,
    /// What the handlers share.
    pub state: AppState,
    data_dir: TempDir,
    stop: oneshot::Sender<()>,
    server: JoinHandle<io::Result<()>>,
}

impl TestApp {
    /// Starts the app.
    pub async fn start() -> TestApp {
        TestApp::launch(Launch::default()).await
    }

    /// Starts the app for `site`.
    pub async fn start_with(site: Site) -> TestApp {
        TestApp::start_full(site, Setup::default()).await
    }

    /// Starts the app waiting for its first admin with `setup`.
    pub async fn start_full(site: Site, setup: Setup) -> TestApp {
        TestApp::launch(Launch {
            site,
            setup,
            ..Launch::default()
        })
        .await
    }

    pub async fn start_openlibrary(openlibrary: url::Url) -> TestApp {
        TestApp::launch(Launch {
            openlibrary,
            audiobooks: true,
            ..Launch::default()
        })
        .await
    }

    /// Starts the app with the Deezer API at `base`: a fake server.
    pub async fn start_deezer(deezer: url::Url) -> TestApp {
        TestApp::launch(Launch {
            deezer,
            ..Launch::default()
        })
        .await
    }

    /// Starts the app without ffmpeg: tracks play as their original files.
    pub async fn start_without_transcoding() -> TestApp {
        TestApp::launch(Launch {
            slots: 0,
            ..Launch::default()
        })
        .await
    }

    /// Starts the app with sign-in through `oidc`, its public URL the address it listens at.
    pub async fn start_oidc(oidc: Oidc) -> TestApp {
        TestApp::launch(Launch {
            oidc,
            ..Launch::default()
        })
        .await
    }

    /// Starts the app with the AI providers of `ai`.
    pub async fn start_ai(ai: Ai) -> TestApp {
        TestApp::launch(Launch {
            ai,
            ..Launch::default()
        })
        .await
    }

    /// Starts the app with the radio streams `streams`, its clicks counted by `clicks`.
    pub async fn start_radio(
        site: Site,
        setup: Setup,
        streams: Streams,
        clicks: Arc<Clicks>,
    ) -> TestApp {
        TestApp::launch(Launch {
            site,
            setup,
            radio: Some((streams, clicks)),
            ..Launch::default()
        })
        .await
    }

    /// Starts the app as `launch` says.
    pub async fn launch(launch: Launch) -> TestApp {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        Self::with_listener(launch, Some(listener)).await
    }

    /// The same state without a TCP listener, for in-process requests to the router.
    pub async fn in_process(launch: Launch) -> TestApp {
        Self::with_listener(launch, None).await
    }

    async fn with_listener(launch: Launch, listener: Option<TcpListener>) -> TestApp {
        let (mut site, oidc) = (launch.site, launch.oidc);
        let (streams, clicks) = launch.radio.unwrap_or_else(no_radio);
        let data_dir = tempfile::Builder::new()
            .prefix("melodico-test-")
            .tempdir()
            .unwrap();
        let base = listener.as_ref().map_or_else(
            || "http://localhost".to_owned(),
            |listener| format!("http://{}", listener.local_addr().unwrap()),
        );
        // OIDC sends the browser back to the public URL.
        if site.public_url.is_none() && oidc.is_configured() {
            site.public_url = Some(base.parse().unwrap());
        }
        let (stop, stopped) = oneshot::channel();
        let db = Db::open(data_dir.path()).await.unwrap();
        let events = Events::default();
        let music_dir = data_dir.path().join("music");
        let audiobooks_dir = launch
            .audiobooks
            .then(|| data_dir.path().join("audiobooks"));
        let (jobs, stopping) = launch::jobs(
            &db,
            &events,
            data_dir.path(),
            &music_dir,
            audiobooks_dir.as_deref(),
        )
        .await;
        let limits = Limits::default();
        let links = Limits::default();
        std::fs::create_dir(data_dir.path().join("secrets")).unwrap();
        std::fs::create_dir(data_dir.path().join("music")).unwrap();
        let master_key = MasterKey::load(None, data_dir.path()).unwrap();
        let state = AppState {
            restored_from: None,
            db: db.clone(),
            signouts: Signouts::new(stopping.clone()),
            limits: limits.clone(),
            links: links.clone(),
            app_limits: Limits::default(),
            setup: launch.setup,
            oidc,
            events: events.clone(),
            stopping: stopping.clone(),
            site: Arc::new(site),
            jobs: jobs.clone(),
            data_dir: data_dir.path().to_path_buf(),
            music_dir: Some(data_dir.path().join("music")),
            lyrics_dir: launch.lyrics_dir,
            audiobooks_dir,
            ffmpeg_path: "ffmpeg".into(),
            waveforms: Arc::default(),
            lrclib: Arc::new(melodico_providers::lrclib::Lrclib::at(launch.lrclib).unwrap()),
            lyrics_reads: Arc::new(tokio::sync::Semaphore::new(2)),
            lyrics_fetch: Arc::default(),
            metrics: None,
            images: Arc::new(Images::new(data_dir.path(), 1 << 20)),
            collages: Collages::start(
                db.clone(),
                events.clone(),
                data_dir.path(),
                Some(music_dir.clone()),
                stopping.clone(),
            ),
            logos: Arc::new(Logos::new(data_dir.path()).unwrap()),
            master_key: Arc::new(master_key),
            streams: Arc::new(streams),
            clicks,
            transcoder: transcoder(launch.slots).await,
            watcher: melodico_scanner::watch::Status::default(),
            now_playing: NowPlaying::start(events.clone(), stopping.clone()),
            openlibrary: launch::books(db.clone(), launch.openlibrary, data_dir.path()),
            deezer: Archive::new(
                Deezer::new(db.clone(), launch.deezer).unwrap(),
                data_dir.path().join("deezer"),
            ),
            ai: launch.ai,
        };
        let server = Self::serve(listener, &state, stopped, stopping);
        let client = client(Arc::new(Jar::default()));
        TestApp {
            base,
            client,
            events,
            db,
            jobs,
            limits,
            links,
            state,
            data_dir,
            stop,
            server,
        }
    }

    fn serve(
        listener: Option<TcpListener>,
        state: &AppState,
        stopped: oneshot::Receiver<()>,
        stopping: CancellationToken,
    ) -> JoinHandle<io::Result<()>> {
        let shutdown = async move {
            stopped.await.ok();
            stopping.cancel();
        };
        if let Some(listener) = listener {
            let app = melodico_server::app(state.clone());
            tokio::spawn(melodico_server::serve(
                listener,
                app,
                shutdown,
                melodico_server::GRACE,
            ))
        } else {
            tokio::spawn(async move {
                shutdown.await;
                Ok(())
            })
        }
    }

    /// The music folder of the app, empty at start.
    pub fn music_dir(&self) -> std::path::PathBuf {
        self.data_dir.path().join("music")
    }

    /// The URL of `path`.
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    pub fn data_dir(&self) -> &Path {
        self.data_dir.path()
    }

    /// Creates `username` with `role` (`admin`, `user` or `listener`), without a password, and a
    /// session of the user: the user's id and a client that sends the session cookie, as the browser
    /// of a signed-in user. Sign-ins with a password are tested in `auth.rs`.
    pub async fn user(&self, username: &str, role: &str) -> (i64, reqwest::Client) {
        let user = NewUser {
            username,
            display_name: username,
            role,
            password_hash: None,
        };
        let id = users::create(&self.db, user).await.unwrap();
        (id, self.session(id, None, None).await)
    }

    /// A new session of the user `id`, from `user_agent` at `ip`: a client that sends its cookie.
    pub async fn session(
        &self,
        id: i64,
        user_agent: Option<&str>,
        ip: Option<&str>,
    ) -> reqwest::Client {
        let cookie = self.cookie(id, user_agent, ip).await;
        let jar = Jar::default();
        jar.add_cookie_str(&cookie, &self.base.parse().unwrap());
        client(Arc::new(jar))
    }

    pub async fn cookie(&self, id: i64, user_agent: Option<&str>, ip: Option<&str>) -> String {
        let (token, session) = sessions::new_token();
        let new = NewSession {
            user_id: id,
            remember: false,
            ip,
            user_agent,
            client_label: None,
            auth_method: "password",
        };
        sessions::create(&self.db, &session, new, now())
            .await
            .unwrap();
        format!("melodico_session={token}")
    }

    /// A new key of an app of the user of `client`, a client of [`TestApp::user`]: its id and the key.
    pub async fn app_key(&self, client: &reqwest::Client) -> (i64, String) {
        let body = serde_json::json!({ "name": "Telefono" });
        let path = "/api/me/app-keys";
        let (status, created) =
            http::send_json(self, client, reqwest::Method::POST, path, Some(body)).await;
        assert_eq!(status, 201);
        let key = created["key"].as_str().unwrap().to_owned();
        (created["id"].as_i64().unwrap(), key)
    }

    pub async fn get(&self, path: &str) -> reqwest::Response {
        self.client.get(self.url(path)).send().await.unwrap()
    }

    /// Counts the AI calls so far for the next day too: they count by day, and midnight may pass before
    /// the test looks at them.
    pub async fn ai_calls_past_midnight(&self) {
        sqlx::query(
            "INSERT INTO ai_usage (user_id, function, day, count)
             SELECT user_id, function, date(day, '+1 day'), count FROM ai_usage",
        )
        .execute(self.db.write())
        .await
        .unwrap();
    }

    /// Shuts the app down as SIGTERM does and removes its files.
    pub async fn stop(self) {
        self.stop.send(()).unwrap();
        let stopped = tokio::time::timeout(Duration::from_secs(15), self.server).await;
        stopped.expect("the app stops").unwrap().unwrap();
        self.jobs.stop(Duration::from_secs(1)).await;
        self.db.close().await;
        self.data_dir.close().unwrap();
    }
}

/// Now, in Unix seconds.
pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    since.as_secs().try_into().unwrap()
}

/// A client with the cookies of `jar`, which keeps those the app sets, as a browser does.
pub fn client(jar: Arc<Jar>) -> reqwest::Client {
    melodico_providers::install_crypto_provider();
    reqwest::Client::builder()
        .cookie_provider(jar)
        .no_proxy()
        .build()
        .unwrap()
}

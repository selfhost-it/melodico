//! The `melodico` binary.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, Subcommand};
use melodico_core::config::Config;
use melodico_core::crypto::MasterKey;
use melodico_core::db::{CHECKPOINT_PERIOD, Db};
use melodico_core::events::Events;
use melodico_core::jobs::{Jobs, schedule};
use melodico_core::now_playing::NowPlaying;
use melodico_media::images::Images;
use melodico_media::logo::Logos;
use melodico_media::radio::Streams;
use melodico_media::transcode::Transcoder;
use melodico_providers::deezer::{self, Archive, Deezer};
use melodico_providers::radio_browser::Clicks;
use melodico_scanner::watch::Status;
use melodico_server::ai::Ai;
use melodico_server::limits::Limits;
use melodico_server::oidc::Oidc;
use melodico_server::{AppState, Collages, Signouts, Site};
use tokio::net::TcpListener;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio_util::sync::CancellationToken;

/// The package version and the commit it was built from (build.rs).
const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("MELODICO_COMMIT"),
    ")"
);

#[derive(Parser)]
#[command(name = "melodico", version = VERSION, about = "melodico, a self-hosted music server")]
struct Cli {
    /// Configuration file [default: ./melodico.toml, if it exists].
    #[arg(long, global = true, env = "MELODICO_CONFIG", value_name = "FILE")]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the server (the default).
    Serve,
    /// Exit 0 if the local server answers on /healthz, 1 if not.
    Healthcheck,
    /// Print the version.
    Version,
    /// Print the schema of the REST API, as JSON.
    Openapi,
    /// Configuration commands.
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
}

#[derive(Subcommand)]
enum ConfigCommand {
    /// Validate the configuration and print the values in effect.
    Check,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let command = cli.command.unwrap_or(Command::Serve);
    if let Command::Version = command {
        println!("melodico {VERSION}");
        return ExitCode::SUCCESS;
    }
    if let Command::Openapi = command {
        let schema = melodico_server::openapi::document();
        println!(
            "{}",
            schema.to_pretty_json().expect("the schema serializes")
        );
        return ExitCode::SUCCESS;
    }
    let config = match Config::load(cli.config.as_deref()) {
        Ok(config) => config,
        Err(e) => return fail(&format!("configuration: {e}")),
    };
    match command {
        Command::Serve => serve(&config),
        Command::Healthcheck => ExitCode::from(u8::from(!melodico_server::healthcheck(
            config.listen.port(),
        ))),
        Command::Config {
            command: ConfigCommand::Check,
        } => match melodico_server::logging::filter(&config.log) {
            Ok(_) => {
                print!(
                    "{}",
                    toml::to_string(&config).expect("the configuration serializes")
                );
                ExitCode::SUCCESS
            }
            Err(e) => fail(&format!("configuration: {e}")),
        },
        Command::Version | Command::Openapi => unreachable!("handled above"),
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("melodico: {message}");
    ExitCode::FAILURE
}

/// The listener of the server, and that of the metrics on an address of their own when they are
/// asked for.
async fn listen(config: &Config) -> Result<(TcpListener, Option<TcpListener>), ExitCode> {
    let listener = TcpListener::bind(config.listen).await.map_err(|e| {
        tracing::error!(listen = %config.listen, error = %e, "cannot listen");
        ExitCode::FAILURE
    })?;
    if !config.metrics.enabled {
        return Ok((listener, None));
    }
    let metrics = TcpListener::bind(config.metrics.listen).await.map_err(|e| {
        tracing::error!(listen = %config.metrics.listen, error = %e, "cannot listen for metrics");
        ExitCode::FAILURE
    })?;
    Ok((listener, Some(metrics)))
}

/// The logos and the streams of the radio stations, and the Deezer archive.
fn providers(db: &Db, config: &Config) -> Result<(Arc<Logos>, Arc<Streams>, Archive), ExitCode> {
    let logos = Logos::new(&config.data_dir).map_err(|e| {
        tracing::error!("radio logos: {e}");
        ExitCode::FAILURE
    })?;
    let streams = Streams::new().map_err(|e| {
        tracing::error!("radio streams: {e}");
        ExitCode::FAILURE
    })?;
    Ok((Arc::new(logos), Arc::new(streams), deezer(db, config)?))
}

/// The file watcher of the music folder, if there is one, and its status.
fn watch(config: &Config, db: &Db, jobs: &Jobs, stopping: &CancellationToken) -> Status {
    let status = Status::default();
    if let Some(music_dir) = config.music_dir.clone() {
        let stop = stopping.clone().cancelled_owned();
        tokio::spawn(melodico_scanner::watch::run(
            db.clone(),
            jobs.clone(),
            music_dir,
            status.clone(),
            stop,
        ));
    }
    status
}

/// The transcoder, if ffmpeg and its encoders are there; else tracks play as their original
/// files, and the log says why.
async fn transcoder(config: &Config) -> Option<Arc<Transcoder>> {
    let max = config.transcode.max_concurrent;
    match Transcoder::detect(&config.ffmpeg_path, &config.ffprobe_path, max).await {
        Ok(transcoder) => Some(Arc::new(transcoder)),
        Err(reason) => {
            tracing::warn!(%reason, "transcoding is off: tracks play as their original files");
            None
        }
    }
}

/// The Deezer client of the API at `deezer.api_url`, else the public one, with its archive in
/// `data_dir/deezer`.
fn deezer(db: &Db, config: &Config) -> Result<Archive, ExitCode> {
    let base = (config.deezer.api_url.clone())
        .unwrap_or_else(|| deezer::BASE_URL.parse().expect("the URL of the Deezer API"));
    let client = Deezer::new(db.clone(), base).map_err(|e| {
        tracing::error!("Deezer: {e}");
        ExitCode::FAILURE
    })?;
    Ok(Archive::new(client, config.data_dir.join("deezer")))
}

/// Logs the address that serves the app.
fn log_listening(config: &Config, listener: &TcpListener) {
    let address = listener
        .local_addr()
        .map_or_else(|_| config.listen.to_string(), |a| a.to_string());
    tracing::info!(%address, version = VERSION, "listening");
}

/// The image service, with its cache at most `images.cache_max_mib`.
fn images(config: &Config) -> Arc<Images> {
    let max_bytes = config.images.cache_max_mib.saturating_mul(1 << 20);
    Arc::new(Images::new(&config.data_dir, max_bytes))
}

/// Serves the metrics on their own listener, until `stopping`.
fn serve_metrics(
    config: &Config,
    listener: TcpListener,
    db: &Db,
    stopping: &CancellationToken,
) -> tokio::task::JoinHandle<std::io::Result<()>> {
    tracing::info!(address = %config.metrics.listen, "serving metrics");
    tokio::spawn(melodico_server::serve(
        listener,
        melodico_server::metrics::app(db.clone()),
        stopping.clone().cancelled_owned(),
        melodico_server::GRACE,
    ))
}

#[tokio::main]
async fn serve(config: &Config) -> ExitCode {
    let (site, oidc, master_key, signals, ai) = match prepare(config) {
        Ok(prepared) => prepared,
        Err(code) => return code,
    };
    let Ok(db) = Db::open(&config.data_dir)
        .await
        .inspect_err(|e| tracing::error!("database: {e}"))
    else {
        return ExitCode::FAILURE;
    };
    let checkpoints = tokio::spawn(db.clone().checkpoint_when_idle(CHECKPOINT_PERIOD));
    let (logos, streams, deezer) = match providers(&db, config) {
        Ok(providers) => providers,
        Err(code) => return code,
    };
    let (listener, metrics_listener) = match listen(config).await {
        Ok(listeners) => listeners,
        Err(code) => return code,
    };
    // Once the address is ours: a second instance that cannot listen leaves the jobs alone.
    let events = Events::default();
    let (data_dir, music_dir) = (&config.data_dir, config.music_dir.as_deref());
    let radio = config.radio_browser.servers.clone();
    let kinds = melodico_server::job_kinds(&db, &events, data_dir, music_dir, radio);
    let Ok(jobs) = Jobs::new(db.clone(), events.clone(), kinds)
        .await
        .inspect_err(|e| tracing::error!("{e}"))
    else {
        return ExitCode::FAILURE;
    };
    let Ok(setup) = melodico_server::setup::first_start(&db, config.initial_admin.as_ref())
        .await
        .inspect_err(|e| tracing::error!("{e}"))
    else {
        return ExitCode::FAILURE;
    };
    let stopping = CancellationToken::new();
    let scheduler = tokio::spawn(schedule::run(jobs.clone(), stopping.clone(), config.jobs));
    tokio::spawn(oidc.clone().keep_discovering(stopping.clone()));
    let watcher = watch(config, &db, &jobs, &stopping);
    log_listening(config, &listener);
    let metrics = metrics_listener.map(|l| serve_metrics(config, l, &db, &stopping));
    let state = AppState {
        db: db.clone(),
        signouts: Signouts::new(stopping.clone()),
        limits: Limits::default(),
        links: Limits::default(),
        app_limits: Limits::default(),
        setup,
        oidc,
        events: events.clone(),
        stopping: stopping.clone(),
        site,
        jobs: jobs.clone(),
        data_dir: config.data_dir.clone(),
        music_dir: config.music_dir.clone(),
        audiobooks_dir: config.audiobooks_dir.clone(),
        ffmpeg_path: config.ffmpeg_path.clone(),
        metrics: config.metrics.enabled.then_some(config.metrics.listen),
        images: images(config),
        collages: Collages::start(
            db.clone(),
            events.clone(),
            &config.data_dir,
            config.music_dir.clone(),
            stopping.clone(),
        ),
        logos,
        streams,
        clicks: Clicks::new(config.radio_browser.servers.clone()),
        master_key: Arc::new(master_key),
        transcoder: transcoder(config).await,
        watcher,
        now_playing: NowPlaying::start(events.clone(), stopping.clone()),
        deezer,
        ai,
    };
    let shutdown = stop_signal(signals, stopping.clone());
    let served = melodico_server::serve(
        listener,
        melodico_server::app(state),
        shutdown,
        melodico_server::GRACE,
    )
    .await;
    stopping.cancel();
    if let Some(metrics) = metrics
        && let Ok(Err(e)) = metrics.await
    {
        tracing::error!(error = %e, "metrics server failed");
    }
    let _ = scheduler.await;
    jobs.stop(JOBS_GRACE).await;
    checkpoints.abort();
    db.close().await;
    if let Err(e) = served {
        tracing::error!(error = %e, "server failed");
        return ExitCode::FAILURE;
    }
    tracing::info!("stopped");
    ExitCode::SUCCESS
}

/// What comes before the database: file mode, logs, signal handlers, folders, public URL, master
/// key, OIDC, the AI providers. The site, OIDC, the master key, the signal handlers and the AI
/// providers, or the exit code.
fn prepare(config: &Config) -> Result<(Arc<Site>, Oidc, MasterKey, StopSignals, Ai), ExitCode> {
    // What melodico creates is open only to its user: the database, its snapshots, the master key.
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    if let Err(e) = melodico_server::logging::init(&config.log) {
        return Err(fail(&format!("configuration: {e}")));
    }
    // Before anything listens: from then on SIGTERM and SIGINT stop the server cleanly.
    let signals = stop_signals().map_err(|e| {
        tracing::error!("signal handlers: {e}");
        ExitCode::FAILURE
    })?;
    match config.check_dirs() {
        Ok(warnings) => warnings
            .iter()
            .for_each(|warning| tracing::warn!("{warning}")),
        Err(e) => {
            tracing::error!("configuration: {e}");
            return Err(ExitCode::FAILURE);
        }
    }
    let site = Arc::new(Site::new(config));
    if !site.secure_context() {
        tracing::warn!(
            "public_url is not https: cookies are not Secure and browsers turn off some features; \
             serve melodico through an HTTPS reverse proxy"
        );
    }
    // A bad key stops the start; the first start generates it.
    let master_key = match MasterKey::from_config(config) {
        Ok(key) => key,
        Err(e) => {
            tracing::error!("master key: {e}");
            return Err(ExitCode::FAILURE);
        }
    };
    let Ok(ai) = Ai::from_config(&config.ai).inspect_err(|e| tracing::error!("configuration: {e}"))
    else {
        return Err(ExitCode::FAILURE);
    };
    match Oidc::from_config(config) {
        Ok(oidc) => Ok((site, oidc, master_key, signals, ai)),
        Err(e) => {
            tracing::error!("configuration: {e}");
            Err(ExitCode::FAILURE)
        }
    }
}

/// How long the running jobs get to stop once the requests have: the whole shutdown stays under
/// the 10 s before SIGKILL.
const JOBS_GRACE: Duration = Duration::from_secs(1);

/// The handlers of SIGTERM and SIGINT.
type StopSignals = (Signal, Signal);

/// The handlers of SIGTERM and SIGINT, registered now: a signal that comes before the server
/// waits for one is kept, not left to the default action that kills the process.
fn stop_signals() -> std::io::Result<StopSignals> {
    Ok((
        signal(SignalKind::terminate())?,
        signal(SignalKind::interrupt())?,
    ))
}

/// SIGTERM or SIGINT: then `stopping` is cancelled.
async fn stop_signal((mut terminate, mut interrupt): StopSignals, stopping: CancellationToken) {
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
    tracing::info!("shutting down");
    stopping.cancel();
}

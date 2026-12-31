//! The `melodico` binary.

mod libraries;
mod providers;
use providers::providers;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, Subcommand};
use melodico_core::config::{Config, unknown_variables};
use melodico_core::crypto::MasterKey;
use melodico_core::db::{CHECKPOINT_PERIOD, Db};
use melodico_core::events::Events;
use melodico_core::jobs::schedule;
use melodico_core::now_playing::NowPlaying;
use melodico_media::images::Images;
use melodico_media::transcode::Transcoder;
use melodico_providers::radio_browser::Clicks;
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
    /// Configuration file [env: `MELODICO_CONFIG`] [default: ./melodico.toml, if it exists].
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the server (the default).
    Serve,
    /// Exit 0 for HTTP 200 on /healthz at the configured listen address, otherwise 1.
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
    /// Check settings and print the effective TOML with secrets hidden.
    ///
    /// Directory access, secret files and the first admin password are checked at server startup.
    Check,
}

fn main() -> ExitCode {
    melodico_core::metrics::metrics();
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
    let file = cli.config.or_else(|| {
        std::env::var_os("MELODICO_CONFIG")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    });
    let config = match Config::load(file.as_deref()) {
        Ok(config) => config,
        Err(e) => {
            // Not in the health check, which a container runs every 30 seconds.
            if !matches!(command, Command::Healthcheck) {
                print_unknown_variables();
            }
            return fail(&format!("configuration: {e}"));
        }
    };
    match command {
        Command::Serve => serve(&config),
        Command::Healthcheck => {
            ExitCode::from(u8::from(!melodico_server::healthcheck(config.listen)))
        }
        Command::Config {
            command: ConfigCommand::Check,
        } => {
            print_unknown_variables();
            match melodico_server::logging::filter(&config.log) {
                Ok(_) => {
                    print!(
                        "{}",
                        toml::to_string(&config).expect("the configuration serializes")
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => fail(&format!("configuration: {e}")),
            }
        }
        Command::Version | Command::Openapi => unreachable!("handled above"),
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("melodico: {message}");
    ExitCode::FAILURE
}

/// Names on stderr the variables that set no key, where no log does: in `config check`, and when a wrong
/// configuration stops the start, since the missing key can be the one of a mistyped variable.
fn print_unknown_variables() {
    if let Some(warning) = unknown_variables() {
        eprintln!("melodico: {warning}");
    }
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

fn start_collages(
    config: &Config,
    db: &Db,
    events: &Events,
    stopping: &CancellationToken,
) -> Collages {
    Collages::start(
        db.clone(),
        events.clone(),
        &config.data_dir,
        config.music_dir.clone(),
        stopping.clone(),
    )
}

/// Serves the metrics on their own listener, until `stopping`.
fn serve_metrics(
    config: &Config,
    listener: TcpListener,
    db: &Db,
    stopping: &CancellationToken,
) -> tokio::task::JoinHandle<std::io::Result<()>> {
    melodico_core::metrics::metrics().monitor_files(config.data_dir.clone(), stopping.clone());
    tracing::info!(address = %config.metrics.listen, "serving metrics");
    tokio::spawn(melodico_server::metrics::serve(
        listener,
        db.clone(),
        stopping.clone(),
    ))
}

#[tokio::main]
async fn serve(config: &Config) -> ExitCode {
    let (site, oidc, master_key, signals, ai) = match prepare(config) {
        Ok(prepared) => prepared,
        Err(code) => return code,
    };
    // Claim the address before consuming a pending restore or touching the running jobs.
    let (listener, metrics_listener) = match listen(config).await {
        Ok(listeners) => listeners,
        Err(code) => return code,
    };
    let restored_from = melodico_core::backup::restore::apply_pending(&config.data_dir);
    let Ok(db) = Db::open(&config.data_dir)
        .await
        .inspect_err(|e| tracing::error!("database: {e}"))
    else {
        return ExitCode::FAILURE;
    };
    let checkpoints = tokio::spawn(db.clone().checkpoint_when_idle(CHECKPOINT_PERIOD));
    let (logos, streams, deezer, openlibrary, lrclib) = match providers(&db, config).await {
        Ok(providers) => providers,
        Err(code) => return code,
    };
    let events = Events::default();
    let restart = melodico_server::restore::Restart::default();
    let Ok((jobs, setup, lyrics)) = libraries::start(&db, &events, config, restart.clone(), lrclib)
        .await
        .inspect_err(|e| tracing::error!("{e}"))
    else {
        return ExitCode::FAILURE;
    };
    let stopping = restart.stopping.clone();
    let scheduler = tokio::spawn(schedule::run(
        jobs.clone(),
        stopping.clone(),
        config.jobs,
        restored_from.is_some(),
    ));
    tokio::spawn(oidc.clone().keep_discovering(stopping.clone()));
    let watcher = libraries::watch(config, &db, &jobs, &stopping);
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
        restored_from,
        music_dir: config.music_dir.clone(),
        lyrics_dir: libraries::lyrics_dir(config),
        audiobooks_dir: config.audiobooks_dir.clone(),
        ffmpeg_path: config.ffmpeg_path.clone(),
        waveforms: Arc::default(),
        media_access: Arc::default(),
        lyrics,
        metrics: config.metrics.enabled.then_some(config.metrics.listen),
        images: images(config),
        collages: start_collages(config, &db, &events, &stopping),
        logos,
        streams,
        clicks: Clicks::new(config.radio_browser.servers.clone()),
        master_key: Arc::new(master_key),
        transcoder: transcoder(config).await,
        watcher,
        now_playing: NowPlaying::start(events.clone(), stopping.clone()),
        deezer,
        openlibrary,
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
    restart.exit_code()
}

/// What comes before the database: file mode, logs, signal handlers, folders, public URL, master
/// key, OIDC, the AI providers. The site, OIDC, the master key, the signal handlers and the AI
/// providers, or the exit code.
fn prepare(config: &Config) -> Result<(Arc<Site>, Oidc, MasterKey, StopSignals, Ai), ExitCode> {
    // What melodico creates is open only to its user: the database, its snapshots, the master key.
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    if let Err(e) = melodico_server::logging::init(&config.log) {
        print_unknown_variables();
        return Err(fail(&format!("configuration: {e}")));
    }
    if let Some(warning) = unknown_variables() {
        tracing::warn!("{warning}");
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
        () = stopping.cancelled() => {}
    }
    tracing::info!("shutting down");
    stopping.cancel();
}

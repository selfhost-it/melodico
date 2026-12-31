use melodico_core::config::Config;
use melodico_core::db::Db;
use melodico_core::events::Events;
use melodico_core::jobs::Jobs;
use melodico_scanner::watch::{self, Status};
use tokio_util::sync::CancellationToken;

pub async fn start(
    db: &Db,
    events: &Events,
    config: &Config,
    restart: melodico_server::restore::Restart,
    lrclib: std::sync::Arc<melodico_providers::lrclib::Lrclib>,
) -> Result<
    (
        Jobs,
        melodico_server::setup::Setup,
        melodico_server::LyricsService,
    ),
    String,
> {
    melodico_core::metrics::LibraryKind::Music.configured(config.music_dir.is_some());
    melodico_core::metrics::LibraryKind::Audiobook.configured(config.audiobooks_dir.is_some());
    if config.metrics.enabled {
        melodico_core::metrics::CollectionHistory::monitor(db.clone(), restart.stopping.clone())
            .await;
    }
    let mut kinds = melodico_server::job_kinds_with_audiobooks(
        db,
        events,
        &config.data_dir,
        config.music_dir.as_deref(),
        config
            .audiobooks_dir
            .clone()
            .map(|root| (root, config.ffprobe_path.clone())),
        config.radio_browser.servers.clone(),
        restart,
    );
    if let (Some(root), Some(mirror)) = (&config.music_dir, lyrics_dir(config)) {
        melodico_scanner::lyrics::include_legacy(&mut kinds, db, root, &mirror);
    }
    let lyrics = melodico_server::LyricsService::new(
        db,
        config.music_dir.clone(),
        lyrics_dir(config),
        lrclib,
    )
    .await?;
    kinds.push(lyrics.job());
    if config.metrics.enabled
        && let Ok(count) = melodico_core::radio::count(db).await
    {
        melodico_core::metrics::metrics().catalog_stations(count);
    }
    if config.metrics.enabled {
        melodico_core::metrics::metrics()
            .observe_libraries(db)
            .await;
    }
    let jobs = Jobs::new(db.clone(), events.clone(), kinds).await?;
    let setup = melodico_server::setup::first_start(db, config.initial_admin.as_ref()).await?;
    Ok((jobs, setup, lyrics))
}

pub fn watch(config: &Config, db: &Db, jobs: &Jobs, stopping: &CancellationToken) -> Status {
    let status = Status::default();
    if let Some(root) = config.music_dir.clone() {
        tokio::spawn(watch::run(
            db.clone(),
            jobs.clone(),
            root,
            status.clone(),
            stopping.clone().cancelled_owned(),
        ));
    }
    if let Some(root) = config.audiobooks_dir.clone() {
        tokio::spawn(watch::run_audiobooks(
            db.clone(),
            jobs.clone(),
            root,
            stopping.clone().cancelled_owned(),
        ));
    }
    status
}

/// A legacy mirror is optional, even when it used to be the selected destination.
pub fn lyrics_dir(config: &Config) -> Option<std::path::PathBuf> {
    match config.legacy_lyrics_dir() {
        Ok(dir) => dir.map(Into::into),
        Err(error) => {
            tracing::warn!("{error}. Ignoring the legacy lyrics folder");
            None
        }
    }
}

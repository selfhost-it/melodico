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
) -> Result<(Jobs, melodico_server::setup::Setup), String> {
    let kinds = melodico_server::job_kinds_with_audiobooks(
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
    let jobs = Jobs::new(db.clone(), events.clone(), kinds).await?;
    let setup = melodico_server::setup::first_start(db, config.initial_admin.as_ref()).await?;
    Ok((jobs, setup))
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

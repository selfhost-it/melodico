use melodico_core::config::Config;
use melodico_core::db::Db;
use melodico_core::events::Events;
use melodico_core::jobs::{JobFn, Jobs};
use melodico_scanner::watch::{self, Status};
use tokio_util::sync::CancellationToken;

pub fn kinds(db: &Db, events: &Events, config: &Config) -> Vec<(&'static str, JobFn)> {
    melodico_server::job_kinds_with_audiobooks(
        db,
        events,
        &config.data_dir,
        config.music_dir.as_deref(),
        config
            .audiobooks_dir
            .clone()
            .map(|root| (root, config.ffprobe_path.clone())),
        config.radio_browser.servers.clone(),
    )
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

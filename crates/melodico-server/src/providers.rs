use melodico_core::{config::Config, db::Db};
use melodico_media::logo::Logos;
use melodico_media::radio::Streams;
use melodico_providers::deezer::{self, Archive, Deezer};
use melodico_providers::lrclib::Lrclib;
use melodico_providers::openlibrary;
use std::{process::ExitCode, sync::Arc};

type Providers = (
    Arc<Logos>,
    Arc<Streams>,
    Archive,
    openlibrary::Archive,
    Arc<Lrclib>,
);
/// The logos and the streams of the radio stations, and metadata archives.
pub(super) async fn providers(db: &Db, config: &Config) -> Result<Providers, ExitCode> {
    let logos = Logos::new(&config.data_dir).map_err(|e| {
        tracing::error!("radio logos: {e}");
        ExitCode::FAILURE
    })?;
    let streams = Streams::new().map_err(|e| {
        tracing::error!("radio streams: {e}");
        ExitCode::FAILURE
    })?;
    if config.metrics.enabled {
        let limit = melodico_core::radio::max_streams(db, melodico_media::radio::MAX_STREAMS).await;
        melodico_core::metrics::radio::capacity(limit);
    }
    let books =
        openlibrary::Archive::from_config(db.clone(), &config.openlibrary, &config.data_dir)
            .map_err(|e| {
                tracing::error!("Open Library: {e}");
                ExitCode::FAILURE
            })?;
    Ok((
        Arc::new(logos),
        Arc::new(streams),
        deezer(db, config)?,
        books,
        Arc::new(Lrclib::new().map_err(|e| {
            tracing::error!("LRCLIB: {e}");
            ExitCode::FAILURE
        })?),
    ))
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

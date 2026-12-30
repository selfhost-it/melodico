//! What a test app starts with, and the defaults: no radio, no Deezer, no AI, ffmpeg of `PATH`.

use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;

use melodico_core::db::Db;
use melodico_core::events::Events;
use melodico_core::jobs::Jobs;
use melodico_media::radio::Streams;
use melodico_media::transcode::Transcoder;
use melodico_providers::radio_browser::Clicks;
use melodico_server::Site;
use melodico_server::ai::Ai;
use melodico_server::oidc::Oidc;
use melodico_server::setup::Setup;
use tokio_util::sync::CancellationToken;

/// An address where nothing listens: no test calls Deezer or radio-browser.
pub(super) fn nowhere() -> url::Url {
    url::Url::parse("http://127.0.0.1:9/").unwrap()
}

/// Radio streams and clicks for tests that play no radio.
pub(super) fn no_radio() -> (Streams, Arc<Clicks>) {
    // No test calls radio-browser: its clicks go to a port where nothing listens.
    (Streams::new().unwrap(), Clicks::new(Some(vec![nowhere()])))
}

/// Run the server jobs with the restore shutdown token and no radio catalog requests.
pub(super) async fn jobs(
    db: &Db,
    events: &Events,
    data: &Path,
    music: &Path,
    audiobooks: Option<&Path>,
    mirror: Option<&Path>,
    endpoint: url::Url,
) -> (Jobs, CancellationToken, melodico_server::LyricsService) {
    let restart = melodico_server::restore::Restart::default();
    let stopping = restart.stopping.clone();
    let books = audiobooks.map(|root| (root.to_owned(), "ffprobe".into()));
    let mut kinds = melodico_server::job_kinds_with_audiobooks(
        db,
        events,
        data,
        Some(music),
        books,
        None,
        restart,
    );
    if let Some(mirror) = mirror {
        melodico_scanner::lyrics::include_legacy(&mut kinds, db, music, mirror);
    }
    for (kind, work) in &mut kinds {
        if *kind == "radio_catalog" {
            *work = Arc::new(|_| Box::pin(async { Ok(()) }));
        }
    }
    let client = melodico_providers::lrclib::Lrclib::at(endpoint).unwrap();
    let lyrics = melodico_server::LyricsService::new(
        db,
        Some(music.to_owned()),
        mirror.map(Path::to_owned),
        Arc::new(client),
    )
    .await
    .unwrap();
    kinds.push(lyrics.job());
    let jobs = Jobs::new(db.clone(), events.clone(), kinds).await.unwrap();
    (jobs, stopping, lyrics)
}

/// The transcoder of the ffmpeg in `PATH`, which the dev shell has, with `slots` slots; none for 0.
pub(super) async fn transcoder(slots: usize) -> Option<Arc<Transcoder>> {
    let (ffmpeg, ffprobe) = ("ffmpeg".as_ref(), "ffprobe".as_ref());
    let found = Transcoder::detect(ffmpeg, ffprobe, NonZeroUsize::new(slots)?).await;
    Some(Arc::new(found.expect("ffmpeg in PATH")))
}

/// What a test app starts with; the defaults suit most tests.
pub struct Launch {
    pub site: Site,
    pub setup: Setup,
    pub oidc: Oidc,
    /// The radio streams and their clicks: none by default.
    pub radio: Option<(Streams, Arc<Clicks>)>,
    /// The transcodes at once: one by default, so a test can take every slot; 0 without ffmpeg.
    pub slots: usize,
    /// The Deezer API: nowhere by default.
    pub deezer: url::Url,
    pub openlibrary: url::Url,
    pub lrclib: url::Url,
    pub lyrics_dir: Option<std::path::PathBuf>,
    /// The AI providers: none by default.
    pub ai: Ai,
    /// With an audiobooks folder, `audiobooks` in the data folder; without one by default.
    pub audiobooks: bool,
}

impl Default for Launch {
    fn default() -> Self {
        Launch {
            site: Site::default(),
            setup: Setup::default(),
            oidc: Oidc::default(),
            radio: None,
            slots: 1,
            deezer: nowhere(),
            openlibrary: nowhere(),
            lrclib: nowhere(),
            lyrics_dir: None,
            ai: Ai::default(),
            audiobooks: false,
        }
    }
}

pub(super) fn books(
    db: melodico_core::db::Db,
    url: url::Url,
    dir: &std::path::Path,
) -> melodico_providers::openlibrary::Archive {
    let config = melodico_core::config::OpenLibrary {
        api_url: Some(url.clone()),
        covers_url: Some(url),
        contact: Some("https://example.org/melodico-tests".into()),
    };
    melodico_providers::openlibrary::Archive::from_config(db, &config, dir).unwrap()
}

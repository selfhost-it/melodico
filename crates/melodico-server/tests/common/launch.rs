//! What a test app starts with, and the defaults: no radio, no Deezer, no AI, ffmpeg of `PATH`.

use std::num::NonZeroUsize;
use std::sync::Arc;

use melodico_media::radio::Streams;
use melodico_media::transcode::Transcoder;
use melodico_providers::radio_browser::Clicks;
use melodico_server::Site;
use melodico_server::ai::Ai;
use melodico_server::oidc::Oidc;
use melodico_server::setup::Setup;

/// An address where nothing listens: no test calls Deezer or radio-browser.
pub(super) fn nowhere() -> url::Url {
    url::Url::parse("http://127.0.0.1:9/").unwrap()
}

/// Radio streams and clicks for tests that play no radio.
pub(super) fn no_radio() -> (Streams, Arc<Clicks>) {
    // No test calls radio-browser: its clicks go to a port where nothing listens.
    (Streams::new().unwrap(), Clicks::new(Some(vec![nowhere()])))
}

/// The transcoder of the ffmpeg in `PATH`, which the dev shell has, with one slot so a test can
/// fill it.
pub(super) async fn transcoder() -> Option<Arc<Transcoder>> {
    let (ffmpeg, ffprobe) = ("ffmpeg".as_ref(), "ffprobe".as_ref());
    let found = Transcoder::detect(ffmpeg, ffprobe, NonZeroUsize::MIN).await;
    Some(Arc::new(found.expect("ffmpeg in PATH")))
}

/// What a test app starts with; the defaults suit most tests.
pub struct Launch {
    pub site: Site,
    pub setup: Setup,
    pub oidc: Oidc,
    /// The radio streams and their clicks: none by default.
    pub radio: Option<(Streams, Arc<Clicks>)>,
    /// With the ffmpeg in `PATH`.
    pub transcoding: bool,
    /// The Deezer API: nowhere by default.
    pub deezer: url::Url,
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
            transcoding: true,
            deezer: nowhere(),
            ai: Ai::default(),
            audiobooks: false,
        }
    }
}

//! Startup configuration: defaults, then `melodico.toml`, then `MELODICO_*` environment variables.
//! melodico never writes the file; the settings editable from the UI live in the database.
//! Every key is described in `docs/configuration.md`.

use std::net::SocketAddr;
use std::num::NonZeroUsize;
use std::path::PathBuf;

use ipnet::IpNet;
use serde::{Deserialize, Serialize};
use url::Url;

mod ai;
mod check;
mod load;
pub mod media;
mod secret;
mod unknown;

pub use ai::{Ai, ApiKey, Ollama};
pub use load::DEFAULT_FILE;
pub use secret::{Secret, read_secret};
pub use unknown::unknown_variables;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Address and port of the HTTP server.
    #[serde(default = "default_listen")]
    pub listen: SocketAddr,
    /// The address users reach melodico at, absolute and without a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_url: Option<Url>,
    /// Database, caches, backups and secrets. Required.
    pub data_dir: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audiobooks_dir: Option<PathBuf>,
    /// Read-only source of lyrics saved to a separate folder by earlier versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lyrics_dir: Option<PathBuf>,
    /// Peers whose `X-Forwarded-For` header is believed.
    #[serde(default = "default_trusted_proxies")]
    pub trusted_proxies: Vec<IpNet>,
    /// Networks whose clients count as "home".
    #[serde(default = "default_home_networks")]
    pub home_networks: Vec<IpNet>,
    /// The master key, from `MELODICO_MASTER_KEY` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_key: Option<Secret>,
    /// The master key, from a file; without either, melodico generates one in `data_dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_key_file: Option<PathBuf>,
    #[serde(default = "default_ffmpeg")]
    pub ffmpeg_path: PathBuf,
    #[serde(default = "default_ffprobe")]
    pub ffprobe_path: PathBuf,
    #[serde(default)]
    pub transcode: Transcode,
    #[serde(default)]
    pub images: Images,
    #[serde(default)]
    pub subsonic: Subsonic,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oidc: Option<Oidc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_admin: Option<InitialAdmin>,
    /// The AI providers, by their keys in the environment.
    #[serde(default, skip_serializing_if = "Ai::is_empty")]
    pub ai: Ai,
    #[serde(default)]
    pub radio_browser: RadioBrowser,
    #[serde(default)]
    pub deezer: Deezer,
    #[serde(default)]
    pub openlibrary: OpenLibrary,
    #[serde(default)]
    pub jobs: Jobs,
    #[serde(default)]
    pub metrics: Metrics,
    #[serde(default)]
    pub log: Log,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Transcode {
    /// Transcodes running at once; more get 503.
    pub max_concurrent: NonZeroUsize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Images {
    /// The ceiling of the image cache, in MiB: past it, the images used least recently go.
    pub cache_max_mib: u64,
}

/// The API of the apps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Subsonic {
    /// The articles that the indexes of artists skip at the start of a name, separated by spaces.
    pub ignored_articles: String,
}

/// Login with an OIDC provider such as Authentik.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Oidc {
    pub issuer_url: Url,
    pub client_id: String,
    /// From `MELODICO_OIDC__CLIENT_SECRET` only; else `client_secret_file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<Secret>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret_file: Option<PathBuf>,
    /// The provider's name on the login button.
    #[serde(default = "default_display_name")]
    pub display_name: String,
    #[serde(default = "default_scopes")]
    pub scopes: Vec<String>,
}

/// The first admin, preset instead of the setup code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialAdmin {
    pub username: String,
    /// From `MELODICO_INITIAL_ADMIN__PASSWORD` only; else `password_file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<Secret>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password_file: Option<PathBuf>,
}

/// The radio-browser API.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RadioBrowser {
    /// The servers to ask, in this order; without them, those of the DNS.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub servers: Option<Vec<Url>>,
}

/// The Deezer API.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Deezer {
    /// The address of the API; without it, `https://api.deezer.com/`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_url: Option<Url>,
}

/// The background jobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Jobs {
    /// Whether the scan, the backup and the radio catalog start at the times of their schedules.
    pub scheduled: bool,
}

/// Prometheus metrics on their own address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Metrics {
    pub enabled: bool,
    pub listen: SocketAddr,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Log {
    /// A tracing filter: a level such as `info`, or directives such as `info,melodico_server=debug`.
    pub level: String,
    pub format: LogFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    Text,
    Json,
}

impl Default for Transcode {
    fn default() -> Self {
        Transcode {
            max_concurrent: std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN),
        }
    }
}

impl Default for Images {
    fn default() -> Self {
        Images {
            cache_max_mib: 2048,
        }
    }
}

impl Default for Subsonic {
    fn default() -> Self {
        Subsonic {
            ignored_articles: "The El La Los Las Le Les Il Lo Gli".to_owned(),
        }
    }
}

impl Default for Jobs {
    fn default() -> Self {
        Jobs { scheduled: true }
    }
}

impl Default for Metrics {
    fn default() -> Self {
        Metrics {
            enabled: false,
            listen: SocketAddr::from(([127, 0, 0, 1], 9747)),
        }
    }
}

impl Default for Log {
    fn default() -> Self {
        Log {
            level: "info".to_owned(),
            format: LogFormat::Text,
        }
    }
}

fn default_listen() -> SocketAddr {
    SocketAddr::from(([0, 0, 0, 0], 4747))
}

fn networks(cidrs: &[&str]) -> Vec<IpNet> {
    cidrs
        .iter()
        .map(|cidr| cidr.parse().expect("a valid CIDR"))
        .collect()
}

fn default_trusted_proxies() -> Vec<IpNet> {
    networks(&["127.0.0.1/32", "::1/128"])
}

fn default_home_networks() -> Vec<IpNet> {
    networks(&["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "fc00::/7"])
}

fn default_ffmpeg() -> PathBuf {
    PathBuf::from("ffmpeg")
}

fn default_ffprobe() -> PathBuf {
    PathBuf::from("ffprobe")
}

fn default_display_name() -> String {
    "Authentik".to_owned()
}

fn default_scopes() -> Vec<String> {
    ["openid", "profile", "email"].map(str::to_owned).to_vec()
}

/// Addresses and optional operator contact sent to Open Library.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OpenLibrary {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_url: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub covers_url: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact: Option<String>,
}

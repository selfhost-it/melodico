//! Loading: defaults, then the TOML file, then `MELODICO_*`, then checks of the values.

use std::fs;
use std::path::Path;

use std::env::{self, VarError};

use figment::providers::{Env, Serialized};
use figment::value::{Dict, Map};
use figment::{Figment, Metadata, Profile, Provider};
use url::Url;

use super::{Config, ai, unknown};

/// The file read when no other is given, if it exists.
pub const DEFAULT_FILE: &str = "melodico.toml";

/// The first-level keys read from the environment as TOML values: the schema's. Other `MELODICO_*`
/// variables are typos or belong to other tools: a warning names them (`unknown::unknown_variables`).
const KEYS: [&str; 23] = [
    "listen",
    "public_url",
    "data_dir",
    "music_dir",
    "audiobooks_dir",
    "lyrics_dir",
    "trusted_proxies",
    "home_networks",
    "master_key_file",
    "ffmpeg_path",
    "ffprobe_path",
    "transcode",
    "images",
    "subsonic",
    "oidc",
    "initial_admin",
    "ai",
    "radio_browser",
    "deezer",
    "openlibrary",
    "jobs",
    "metrics",
    "log",
];

/// The secrets: the key, the variable that gives it, the key of the file that can give it instead.
/// Never in `melodico.toml`: on NixOS that file is in the Nix store, readable by every user. The keys
/// of the AI providers are in [`ai::SECRETS`].
const SECRETS: [(&str, &str, &str); 3] = [
    ("master_key", "MELODICO_MASTER_KEY", "master_key_file"),
    (
        "oidc.client_secret",
        "MELODICO_OIDC__CLIENT_SECRET",
        "oidc.client_secret_file",
    ),
    (
        "initial_admin.password",
        "MELODICO_INITIAL_ADMIN__PASSWORD",
        "initial_admin.password_file",
    ),
];

impl Config {
    /// Loads the configuration from `file`, or from `./melodico.toml` if it exists, and the
    /// environment. `MELODICO_<KEY>` sets a key, nested with `__` (`MELODICO_LOG__FORMAT`);
    /// `MELODICO_LOG` sets `log.level`. The error names the key and the reason.
    pub fn load(file: Option<&Path>) -> Result<Config, String> {
        let mut figment = Figment::new();
        match file {
            Some(path) if !path.is_file() => {
                return Err(format!(
                    "configuration file {}: not found or not a file",
                    path.display()
                ));
            }
            Some(path) => figment = figment.merge(TomlFile(path)),
            None if Path::new(DEFAULT_FILE).is_file() => {
                figment = figment.merge(TomlFile(Path::new(DEFAULT_FILE)));
            }
            None => {}
        }
        for (key, variable, file_key) in every_secret() {
            if figment.find_value(key).is_ok() {
                return Err(format!(
                    "{key}: secrets are not allowed in the configuration file: set {variable} \
                     or {file_key}"
                ));
            }
        }
        // Figment filters by name, before it parses values. Skip empty assignments
        // here so they neither replace the file nor create an incomplete section.
        let variables = Env::prefixed("MELODICO_");
        let empty: Vec<String> = variables
            .clone()
            .lowercase(false)
            .iter()
            .filter(|(_, value)| value.is_empty())
            .map(|(key, _)| key.as_str().to_owned())
            .collect();
        let variables = variables.filter(move |key| !empty.iter().any(|k| k == key.as_str()));
        let mut figment = figment
            .merge(
                variables
                    .clone()
                    .ignore(&["LOG"])
                    .split("__")
                    .filter(|key| is_key(key.as_str())),
            )
            .merge(variables.only(&["LOG"]).map(|_| "log.level".into()));
        // As text, as given: a secret made of digits is not a number. An empty variable is not set.
        for (key, variable, _) in every_secret() {
            match env::var(variable) {
                Ok(value) if !value.is_empty() => {
                    figment = figment.merge(Serialized::default(key, value));
                }
                Ok(_) | Err(VarError::NotPresent) => {}
                Err(VarError::NotUnicode(_)) => return Err(format!("{variable}: not valid UTF-8")),
            }
        }
        let mut config: Config = figment.extract().map_err(|errors| {
            errors
                .into_iter()
                .map(|e| unknown::explain(&e))
                .collect::<Vec<_>>()
                .join("; ")
        })?;
        if config.data_dir.as_os_str().is_empty() {
            return Err("data_dir: must not be empty".to_owned());
        }
        if config
            .lyrics_dir
            .as_ref()
            .is_some_and(|path| !path.is_absolute())
        {
            return Err("lyrics_dir: use an absolute path".to_owned());
        }
        if let Some(url) = &config.public_url {
            public_url(url).map_err(|reason| format!("public_url: {reason}"))?;
        }
        let [master_key, client_secret, password] = SECRETS;
        one_source(
            config.master_key.is_some(),
            config.master_key_file.is_some(),
            false,
            master_key,
        )?;
        if let Some(oidc) = &config.oidc {
            one_source(
                oidc.client_secret.is_some(),
                oidc.client_secret_file.is_some(),
                true,
                client_secret,
            )?;
        }
        if let Some(admin) = &config.initial_admin {
            one_source(
                admin.password.is_some(),
                admin.password_file.is_some(),
                true,
                password,
            )?;
        }
        config.ai.check()?;
        if let Some(contact) = &mut config.openlibrary.contact {
            *contact = contact.trim().to_owned();
            check_contact(contact)?;
        }
        Ok(config)
    }
}

fn check_contact(contact: &str) -> Result<(), String> {
    let email = contact.split_once('@').is_some_and(|(local, host)| {
        !local.is_empty() && !host.is_empty() && !host.contains('@') && !contact.contains('/')
    });
    let web = Url::parse(contact).is_ok_and(|url| matches!(url.scheme(), "http" | "https"));
    if !(3..=254).contains(&contact.len())
        || !contact.bytes().all(|b| b.is_ascii_graphic())
        || !(email || web)
    {
        return Err("openlibrary.contact: an email address or an http(s) URL".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;

/// A TOML file, read with the `toml` crate the workspace already uses (figment's own reader
/// brings an older one).
struct TomlFile<'a>(&'a Path);

impl Provider for TomlFile<'_> {
    fn metadata(&self) -> Metadata {
        Metadata::from("TOML file", self.0)
    }

    fn data(&self) -> Result<Map<Profile, Dict>, figment::Error> {
        let text = fs::read_to_string(self.0).map_err(|e| e.to_string())?;
        let table: toml::Table = toml::from_str(&text).map_err(|e| syntax_error(&text, &e))?;
        Serialized::defaults(table).data()
    }
}

/// The parser's message and where it stopped, without the line it would quote: a secret written
/// inline by mistake can be on that line.
fn syntax_error(text: &str, error: &toml::de::Error) -> String {
    let Some(before) = error.span().and_then(|span| text.get(..span.start)) else {
        return error.message().to_owned();
    };
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let column = before[line_start..].chars().count() + 1;
    format!("line {line}, column {column}: {}", error.message())
}

/// Whether the variable of `key`, in the variable's case (`DATA_DIR`, `LOG.FORMAT`), is read as a TOML value:
/// its first part is a key of the schema, and it is no secret.
pub(super) fn is_key(key: &str) -> bool {
    let first = key.split('.').next().unwrap_or_default();
    KEYS.iter().any(|known| known.eq_ignore_ascii_case(first))
        && !every_secret().any(|(secret, ..)| secret.eq_ignore_ascii_case(key))
}

/// Every secret: those above and the keys of the AI providers.
pub(super) fn every_secret() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    SECRETS.into_iter().chain(ai::SECRETS)
}

/// A secret comes from its variable or from its file, not both; from one of them if `required`.
pub(super) fn one_source(
    value: bool,
    file: bool,
    required: bool,
    (key, variable, file_key): (&str, &str, &str),
) -> Result<(), String> {
    match (value, file) {
        (true, true) => Err(format!("{key}: set {variable} or {file_key}, not both")),
        (false, false) if required => Err(format!("{key}: missing: set {variable} or {file_key}")),
        _ => Ok(()),
    }
}

/// `public_url` is absolute and has no path: melodico lives at the root of its domain.
fn public_url(url: &Url) -> Result<(), &'static str> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err("must start with http:// or https://");
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err("must have no path, for example https://musica.example.org");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("must have no user or password");
    }
    Ok(())
}

//! The configuration reference and the example file follow the schema: every key, and no other.

use std::collections::BTreeSet;
use std::fmt::Debug;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::str::FromStr;

use melodico_core::config::{
    Ai, ApiKey, Config, Deezer, Images, InitialAdmin, Jobs, Log, LogFormat, Metrics, Oidc, Ollama,
    RadioBrowser, Secret, Subsonic, Transcode,
};

/// The secrets: only in the environment, never in the example file.
const SECRETS: [&str; 10] = [
    "master_key",
    "oidc.client_secret",
    "initial_admin.password",
    "ai.openai.api_key",
    "ai.google.api_key",
    "ai.anthropic.api_key",
    "ai.xai.api_key",
    "ai.moonshot.api_key",
    "ai.ollama.token",
    "ai.ollama.password",
];

fn repository_file(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn parse<T: FromStr>(value: &str) -> T
where
    T::Err: Debug,
{
    value.parse().expect("a valid value")
}

/// An API key given both ways, so that both keys show.
fn api_key() -> ApiKey {
    ApiKey {
        api_key: Some(Secret::new("key")),
        api_key_file: Some(PathBuf::from("/run/secrets/key")),
    }
}

/// Every key of the schema, as dotted paths. The struct literal stops compiling when a key is added,
/// and points here.
fn schema_keys() -> BTreeSet<String> {
    let path = PathBuf::from;
    let every_key_set = Config {
        listen: parse("0.0.0.0:4747"),
        public_url: Some(parse("https://musica.example.org")),
        data_dir: path("/data"),
        music_dir: Some(path("/music")),
        audiobooks_dir: Some(path("/audiobooks")),
        lyrics_dir: Some(path("/lyrics")),
        trusted_proxies: vec![],
        home_networks: vec![],
        master_key: Some(Secret::new("key")),
        master_key_file: Some(path("/run/secrets/master.key")),
        ffmpeg_path: path("ffmpeg"),
        ffprobe_path: path("ffprobe"),
        transcode: Transcode {
            max_concurrent: parse("1"),
        },
        images: Images { cache_max_mib: 1 },
        subsonic: Subsonic {
            ignored_articles: String::new(),
        },
        oidc: Some(Oidc {
            issuer_url: parse("https://auth.example.org"),
            client_id: String::new(),
            client_secret: Some(Secret::new("secret")),
            client_secret_file: Some(path("/run/secrets/oidc")),
            display_name: String::new(),
            scopes: vec![],
        }),
        initial_admin: Some(InitialAdmin {
            username: String::new(),
            password: Some(Secret::new("password")),
            password_file: Some(path("/run/secrets/admin")),
        }),
        ai: Ai {
            openai: Some(api_key()),
            google: Some(api_key()),
            anthropic: Some(api_key()),
            xai: Some(api_key()),
            moonshot: Some(api_key()),
            ollama: Some(Ollama {
                url: Some(parse("http://ollama:11434")),
                token: Some(Secret::new("token")),
                token_file: Some(path("/run/secrets/token")),
                username: Some(String::new()),
                password: Some(Secret::new("password")),
                password_file: Some(path("/run/secrets/password")),
            }),
        },
        radio_browser: RadioBrowser {
            servers: Some(vec![]),
        },
        openlibrary: melodico_core::config::OpenLibrary {
            api_url: Some(parse("https://openlibrary.org/")),
            covers_url: Some(parse("https://covers.openlibrary.org/")),
            contact: Some("https://example.org".into()),
        },
        deezer: Deezer {
            api_url: Some(parse("https://api.deezer.com/")),
        },
        jobs: Jobs { scheduled: true },
        metrics: Metrics {
            enabled: false,
            listen: parse("127.0.0.1:9747"),
        },
        log: Log {
            level: String::new(),
            format: LogFormat::Text,
        },
    };
    keys(&toml::Table::try_from(every_key_set).expect("the configuration serializes"))
}

fn keys(table: &toml::Table) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for (key, value) in table {
        match value {
            toml::Value::Table(section) => {
                keys.extend(
                    self::keys(section)
                        .into_iter()
                        .map(|inner| format!("{key}.{inner}")),
                );
            }
            _ => {
                keys.insert(key.clone());
            }
        }
    }
    keys
}

#[test]
fn the_reference_documents_every_key_with_its_variable() {
    let reference = repository_file("docs/configuration.md");
    let documented: BTreeSet<String> = reference
        .lines()
        .filter_map(|line| line.strip_prefix("### `")?.strip_suffix('`'))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        documented,
        schema_keys(),
        "the ### headings of docs/configuration.md"
    );
    for key in documented {
        let variable = format!("MELODICO_{}", key.to_uppercase().replace('.', "__"));
        assert!(
            reference.contains(&format!("`{variable}`")),
            "{variable} is not documented"
        );
    }
}

/// `# key = value` and `# [section]` lines are commented settings; other comments are prose. A
/// section can be nested: `# [ai.openai]`.
fn uncomment(line: &str) -> &str {
    let setting = |name: &str| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '_' || c == '.')
    };
    match line.strip_prefix("# ") {
        Some(rest) if rest.split_once(" = ").is_some_and(|(key, _)| setting(key)) => rest,
        Some(rest)
            if rest
                .strip_prefix('[')
                .and_then(|r| r.strip_suffix(']'))
                .is_some_and(setting) =>
        {
            rest
        }
        _ => line,
    }
}

#[test]
fn the_example_file_is_valid_and_has_every_key_but_the_secrets_once_uncommented() {
    let example = repository_file("deploy/melodico.toml.example");
    toml::from_str::<Config>(&example).expect("the example as it is");
    let uncommented: String = example
        .lines()
        .map(|line| uncomment(line).to_owned() + "\n")
        .collect();
    toml::from_str::<Config>(&uncommented).expect("the example with every setting uncommented");
    let table: toml::Table = toml::from_str(&uncommented).expect("TOML");
    let mut expected = schema_keys();
    expected.retain(|key| !SECRETS.contains(&key.as_str()));
    assert_eq!(keys(&table), expected);
}

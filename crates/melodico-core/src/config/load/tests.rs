#![allow(
    clippy::result_large_err,
    reason = "figment::Jail closures return figment::Error"
)]

use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use figment::Jail;

use crate::config::{
    Config, Deezer, Images, InitialAdmin, Jobs, Log, LogFormat, Metrics, Oidc, RadioBrowser,
    Subsonic, Transcode,
};

fn parse<T: FromStr>(value: &str) -> T
where
    T::Err: Debug,
{
    value.parse().expect("a valid value")
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// The error of a configuration that must not load, lower-cased: figment writes keys from the
/// environment in upper case.
fn error(file: Option<&str>) -> String {
    Config::load(file.map(Path::new))
        .expect_err("an invalid configuration")
        .to_lowercase()
}

#[test]
fn only_data_dir_is_required() {
    Jail::expect_with(|jail| {
        assert!(error(None).contains("data_dir"));
        jail.set_env("MELODICO_DATA_DIR", "/srv/melodico");
        let config = Config::load(None).expect("a valid configuration");
        assert_eq!(config.listen, parse("0.0.0.0:4747"));
        assert_eq!(config.data_dir, PathBuf::from("/srv/melodico"));
        assert!(config.lyrics_dir.is_none());
        assert_eq!(
            (
                &config.public_url,
                &config.music_dir,
                &config.audiobooks_dir
            ),
            (&None, &None, &None)
        );
        let networks = |cidrs: &[&str]| cidrs.iter().map(|cidr| parse(cidr)).collect::<Vec<_>>();
        assert_eq!(
            config.trusted_proxies,
            networks(&["127.0.0.1/32", "::1/128"])
        );
        assert_eq!(
            config.home_networks,
            networks(&["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "fc00::/7"])
        );
        assert_eq!(config.master_key_file, None);
        assert_eq!(config.ffmpeg_path, PathBuf::from("ffmpeg"));
        assert_eq!(config.ffprobe_path, PathBuf::from("ffprobe"));
        let cores = std::thread::available_parallelism().expect("the number of cores");
        assert_eq!(config.transcode.max_concurrent, cores);
        assert_eq!(config.images.cache_max_mib, 2048);
        assert_eq!((&config.oidc, &config.initial_admin), (&None, &None));
        assert_eq!(
            config.metrics,
            Metrics {
                enabled: false,
                listen: parse("127.0.0.1:9747")
            }
        );
        assert_eq!(
            config.log,
            Log {
                level: "info".to_owned(),
                format: LogFormat::Text
            }
        );
        Ok(())
    });
}

#[test]
fn the_file_beats_the_defaults_and_the_environment_beats_the_file() {
    Jail::expect_with(|jail| {
        jail.create_file(
            "melodico.toml",
            r#"
                listen = "127.0.0.1:8000"
                data_dir = "/var/lib/melodico"

                [oidc]
                issuer_url = "https://auth.example.org/application/o/melodico/"
                client_id = "melodico"
                client_secret_file = "/run/secrets/oidc"

                [log]
                level = "debug"
                format = "json"
            "#,
        )?;
        jail.set_env("MELODICO_LISTEN", "127.0.0.1:9000");
        jail.set_env("MELODICO_LOG", "warn");
        let config = Config::load(None).expect("a valid configuration");
        assert_eq!(config.listen, parse("127.0.0.1:9000"));
        assert_eq!(config.data_dir, PathBuf::from("/var/lib/melodico"));
        assert_eq!(
            config.log,
            Log {
                level: "warn".to_owned(),
                format: LogFormat::Json
            }
        );
        let oidc = config.oidc.expect("the OIDC settings");
        assert_eq!(oidc.client_id, "melodico");
        assert_eq!(oidc.display_name, "Authentik");
        assert_eq!(oidc.scopes, strings(&["openid", "profile", "email"]));
        Ok(())
    });
}

#[test]
fn a_file_given_replaces_melodico_toml() {
    Jail::expect_with(|jail| {
        jail.create_file("melodico.toml", r#"data_dir = "/a""#)?;
        jail.create_file("other.toml", r#"data_dir = "/b""#)?;
        let config = Config::load(Some(Path::new("other.toml"))).expect("a valid configuration");
        assert_eq!(config.data_dir, PathBuf::from("/b"));
        let missing = error(Some("missing.toml"));
        assert!(
            missing.contains("missing.toml") && missing.contains("not found or not a file"),
            "{missing}"
        );
        Ok(())
    });
}

#[test]
fn metrics_environment_overrides_each_file_value_only_when_nonempty() {
    Jail::expect_with(|jail| {
        jail.set_env("MELODICO_DATA_DIR", "/data");
        let read = || Config::load(None).unwrap().metrics;
        jail.set_env("MELODICO_METRICS__ENABLED", "");
        jail.set_env("MELODICO_METRICS__LISTEN", "");
        assert!(!read().enabled);
        jail.create_file(
            "melodico.toml",
            r#"
[metrics]
enabled = true
listen = "127.0.0.1:8001"
"#,
        )?;
        assert!(read().enabled);
        assert_eq!(read().listen, parse("127.0.0.1:8001"));
        jail.set_env("MELODICO_METRICS__ENABLED", "false");
        assert!(!read().enabled);
        assert_eq!(read().listen, parse("127.0.0.1:8001"));
        jail.set_env("MELODICO_METRICS__LISTEN", "127.0.0.1:8002");
        assert_eq!(read().listen, parse("127.0.0.1:8002"));
        assert!(!read().enabled);
        jail.create_file("off.toml", "[metrics]\nenabled = false")?;
        jail.set_env("MELODICO_METRICS__ENABLED", "true");
        assert!(
            Config::load(Some(Path::new("off.toml")))
                .unwrap()
                .metrics
                .enabled
        );
        Ok(())
    });
}

#[test]
fn every_key_can_be_set_from_the_environment() {
    Jail::expect_with(|jail| {
        for (name, value) in [
            ("MELODICO_LISTEN", "127.0.0.1:9000"),
            ("MELODICO_PUBLIC_URL", "https://musica.example.org"),
            ("MELODICO_DATA_DIR", "/data"),
            ("MELODICO_MUSIC_DIR", "/music"),
            ("MELODICO_AUDIOBOOKS_DIR", "/audiobooks"),
            ("MELODICO_LYRICS_DIR", "/lyrics"),
            ("MELODICO_TRUSTED_PROXIES", r#"["10.0.0.2/32", "fd00::/8"]"#),
            ("MELODICO_HOME_NETWORKS", r#"["100.64.0.0/10"]"#),
            ("MELODICO_MASTER_KEY_FILE", "/run/secrets/master.key"),
            ("MELODICO_FFMPEG_PATH", "/usr/bin/ffmpeg"),
            ("MELODICO_FFPROBE_PATH", "/usr/bin/ffprobe"),
            ("MELODICO_TRANSCODE__MAX_CONCURRENT", "3"),
            ("MELODICO_IMAGES__CACHE_MAX_MIB", "512"),
            ("MELODICO_SUBSONIC__IGNORED_ARTICLES", "The Il"),
            (
                "MELODICO_OIDC__ISSUER_URL",
                "https://auth.example.org/application/o/melodico/",
            ),
            // Digits alone read as a number: quoted, they are text.
            ("MELODICO_OIDC__CLIENT_ID", r#""12345""#),
            ("MELODICO_OIDC__CLIENT_SECRET_FILE", "/run/secrets/oidc"),
            ("MELODICO_OIDC__DISPLAY_NAME", "Casa"),
            ("MELODICO_OIDC__SCOPES", r#"["openid", "groups"]"#),
            ("MELODICO_INITIAL_ADMIN__USERNAME", "admin"),
            (
                "MELODICO_INITIAL_ADMIN__PASSWORD_FILE",
                "/run/secrets/admin",
            ),
            (
                "MELODICO_RADIO_BROWSER__SERVERS",
                r#"["http://127.0.0.1:1/"]"#,
            ),
            ("MELODICO_DEEZER__API_URL", "http://127.0.0.1:1/"),
            ("MELODICO_JOBS__SCHEDULED", "false"),
            ("MELODICO_METRICS__ENABLED", "true"),
            ("MELODICO_METRICS__LISTEN", "0.0.0.0:9747"),
            ("MELODICO_LOG", "debug"),
            ("MELODICO_LOG__FORMAT", "json"),
            ("MELODICO_OTHER_TOOL_SETTING", "a variable of another tool"),
        ] {
            jail.set_env(name, value);
        }
        let expected = Config {
            listen: parse("127.0.0.1:9000"),
            public_url: Some(parse("https://musica.example.org")),
            data_dir: PathBuf::from("/data"),
            music_dir: Some(PathBuf::from("/music")),
            audiobooks_dir: Some(PathBuf::from("/audiobooks")),
            lyrics_dir: Some(PathBuf::from("/lyrics")),
            trusted_proxies: vec![parse("10.0.0.2/32"), parse("fd00::/8")],
            home_networks: vec![parse("100.64.0.0/10")],
            master_key: None,
            master_key_file: Some(PathBuf::from("/run/secrets/master.key")),
            ffmpeg_path: PathBuf::from("/usr/bin/ffmpeg"),
            ffprobe_path: PathBuf::from("/usr/bin/ffprobe"),
            transcode: Transcode {
                max_concurrent: parse("3"),
            },
            images: Images { cache_max_mib: 512 },
            subsonic: Subsonic {
                ignored_articles: "The Il".to_owned(),
            },
            oidc: Some(Oidc {
                issuer_url: parse("https://auth.example.org/application/o/melodico/"),
                client_id: "12345".to_owned(),
                client_secret: None,
                client_secret_file: Some(PathBuf::from("/run/secrets/oidc")),
                display_name: "Casa".to_owned(),
                scopes: strings(&["openid", "groups"]),
            }),
            initial_admin: Some(InitialAdmin {
                username: "admin".to_owned(),
                password: None,
                password_file: Some(PathBuf::from("/run/secrets/admin")),
            }),
            ai: crate::config::Ai::default(),
            radio_browser: RadioBrowser {
                servers: Some(vec![parse("http://127.0.0.1:1/")]),
            },
            openlibrary: crate::config::OpenLibrary::default(),
            deezer: Deezer {
                api_url: Some(parse("http://127.0.0.1:1/")),
            },
            jobs: Jobs { scheduled: false },
            metrics: Metrics {
                enabled: true,
                listen: parse("0.0.0.0:9747"),
            },
            log: Log {
                level: "debug".to_owned(),
                format: LogFormat::Json,
            },
        };
        assert_eq!(Config::load(None).expect("a valid configuration"), expected);
        Ok(())
    });
}

#[test]
fn an_invalid_value_names_its_key_and_the_reason() {
    for (name, value, expected) in [
        ("MELODICO_LISTEN", "nowhere", "listen"),
        ("MELODICO_LYRICS_DIR", "relative", "lyrics_dir"),
        ("MELODICO_DATA_DIR", "\"\"", "data_dir: must not be empty"),
        ("MELODICO_PUBLIC_URL", "musica.example.org", "public_url"),
        (
            "MELODICO_PUBLIC_URL",
            "ftp://musica.example.org",
            "public_url: must start with http",
        ),
        (
            "MELODICO_PUBLIC_URL",
            "https://example.org/melodico",
            "public_url: must have no path",
        ),
        (
            "MELODICO_PUBLIC_URL",
            "https://me:pw@example.org",
            "public_url: must have no user",
        ),
        (
            "MELODICO_TRUSTED_PROXIES",
            r#"["10.0.0.1/33"]"#,
            "trusted_proxies",
        ),
        ("MELODICO_HOME_NETWORKS", "10.0.0.0/8", "home_networks"),
        (
            "MELODICO_TRANSCODE__MAX_CONCURRENT",
            "0",
            "transcode.max_concurrent",
        ),
        ("MELODICO_METRICS__ENABLED", "maybe", "metrics.enabled"),
        ("MELODICO_METRICS__LISTEN", "localhost", "metrics.listen"),
        ("MELODICO_LOG__FORMAT", "xml", "log.format"),
        ("MELODICO_LOG__COLOR", "yes", "color"),
        (
            "MELODICO_OIDC__ISSUER_URL",
            "https://auth.example.org",
            "client_id",
        ),
    ] {
        Jail::expect_with(|jail| {
            jail.set_env("MELODICO_DATA_DIR", "/data");
            jail.set_env(name, value);
            let error = error(None);
            assert!(error.contains(expected), "{name}={value}: {error}");
            Ok(())
        });
    }
}

#[test]
fn an_unknown_key_in_the_file_is_an_error() {
    Jail::expect_with(|jail| {
        jail.create_file(
            "melodico.toml",
            "data_dir = \"/data\"\nlisten_on = \"[::]:80\"\n",
        )?;
        let error = error(None);
        assert!(
            error.contains("listen_on") && error.contains("melodico.toml"),
            "{error}"
        );
        jail.create_file("melodico.toml", "data_dir = \"/data\"\nlisten =\n")?;
        let error = self::error(None);
        assert!(error.contains("melodico.toml"), "{error}");
        Ok(())
    });
}

#[test]
fn openlibrary_contact() {
    Jail::expect_with(|jail| {
        jail.set_env("MELODICO_DATA_DIR", "/data");
        let key = "MELODICO_OPENLIBRARY__CONTACT";
        for value in ["a@b", "https://example.org/contact"] {
            jail.set_env(key, format!(" {value} "));
            assert_eq!(
                Config::load(None).unwrap().openlibrary.contact.as_deref(),
                Some(value)
            );
        }
        for bad in ["x@", "a@b@c", "ftp://example.org", "x y@b", "è@b", "nobody"] {
            jail.set_env(key, bad);
            assert!(error(None).contains("openlibrary.contact"));
        }
        Ok(())
    });
}

//! The command line: subcommands, configuration check and usage errors.

use std::ffi::OsStr;
use std::fs;
use std::net::TcpListener;
use std::os::unix::ffi::OsStrExt;
use std::process::{Command, Output};

fn melodico<S: AsRef<OsStr>>(args: &[S], env: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_melodico"))
        .args(args)
        .env_remove("MELODICO_CONFIG")
        .env("MELODICO_DATA_DIR", "/var/lib/melodico-test")
        .envs(env.iter().copied())
        .output()
        .expect("run melodico")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn assert_usage_error(out: &Output) {
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Usage: melodico"));
}

#[test]
fn version_prints_package_version_and_commit() {
    let commit = env!("MELODICO_COMMIT");
    assert!(
        commit == "unknown"
            || (commit.len() == 12 && commit.bytes().all(|b| b.is_ascii_hexdigit())),
        "commit {commit}"
    );
    let expected = format!("melodico {} ({commit})", env!("CARGO_PKG_VERSION"));
    for args in [["--version"], ["version"]] {
        let out = melodico(&args, &[]);
        assert!(out.status.success());
        assert_eq!(stdout(&out).trim(), expected);
    }
}

#[test]
fn help_lists_the_subcommands() {
    let out = melodico(&["--help"], &[]);
    assert!(out.status.success());
    for command in ["serve", "healthcheck", "version", "config"] {
        assert!(stdout(&out).contains(command), "{command} missing");
    }
}

#[test]
fn unknown_argument_fails_with_usage() {
    assert_usage_error(&melodico(&["--bogus"], &[]));
    assert_usage_error(&melodico(&["version", "extra"], &[]));
}

#[test]
fn non_utf8_argument_fails_with_usage() {
    assert_usage_error(&melodico(&[OsStr::from_bytes(b"\xff")], &[]));
}

#[test]
fn config_check_prints_the_values_in_effect() {
    let env = [
        ("MELODICO_LISTEN", "127.0.0.1:9000"),
        ("MELODICO_LOG__FORMAT", "json"),
        ("MELODICO_COLOUR", "s3cret-red"),
    ];
    let out = melodico(&["config", "check"], &env);
    assert!(out.status.success());
    // The variable that sets no key: its name on stderr, never its value.
    let warning = stderr(&out);
    assert!(
        warning.contains("MELODICO_COLOUR") && !warning.contains("s3cret"),
        "{warning}"
    );
    let printed: toml::Table = stdout(&out).parse().expect("TOML");
    assert_eq!(printed["listen"].as_str(), Some("127.0.0.1:9000"));
    assert_eq!(printed["log"]["format"].as_str(), Some("json"));
    assert_eq!(printed["log"]["level"].as_str(), Some("info"));
}

#[test]
fn config_check_ignores_empty_example_variables() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("melodico.toml"),
        r#"
            data_dir = "/data"
            music_dir = "/music"
            public_url = "https://music.example.org"
            [log]
            level = "debug"
        "#,
    )
    .unwrap();
    let mut check = Command::new(env!("CARGO_BIN_EXE_melodico"));
    check
        .current_dir(dir.path())
        .env_clear()
        .args(["config", "check"]);
    let expected = check.output().unwrap();
    assert!(expected.status.success(), "{}", stderr(&expected));

    let example = include_str!("../../../deploy/melodico.env.example");
    for line in example.lines() {
        if let Some((name, _)) = line
            .strip_prefix("# ")
            .and_then(|line| line.split_once('='))
            && (name.starts_with("MELODICO_") || name == "TZ")
        {
            check.env(name, "");
        }
    }
    for key in [
        "MELODICO_DATA_DIR",
        "MELODICO_MUSIC_DIR",
        "MELODICO_AUDIOBOOKS_DIR",
        "MELODICO_LOG",
        "MELODICO_LOG__FORMAT",
        "MELODICO_LOG__COLOUR",
        "MELODICO_LISTEN",
    ] {
        check.env(key, "");
    }
    let out = check.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), stdout(&expected));
    assert_eq!(stderr(&out), stderr(&expected));
}

#[test]
fn config_check_ignores_empty_config_path() {
    let args = ["config", "check"];
    let expected = melodico(&args, &[]);
    let out = melodico(&args, &[("MELODICO_CONFIG", "")]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), stdout(&expected));
    assert_eq!(stderr(&out), stderr(&expected));
}

#[test]
fn config_check_reads_the_file_given_and_the_environment_wins() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("custom.toml");
    fs::write(
        &file,
        "listen = \"127.0.0.1:7000\"\ndata_dir = \"/srv/melodico\"\n",
    )
    .unwrap();
    let file = file.to_str().unwrap();
    for (args, env) in [
        (vec!["--config", file, "config", "check"], vec![]),
        (vec!["config", "check", "--config", file], vec![]),
        (vec!["config", "check"], vec![("MELODICO_CONFIG", file)]),
    ] {
        let out = melodico(&args, &env);
        assert!(out.status.success(), "{args:?}: {}", stderr(&out));
        let printed: toml::Table = stdout(&out).parse().expect("TOML");
        assert_eq!(printed["listen"].as_str(), Some("127.0.0.1:7000"));
        // `melodico()` sets MELODICO_DATA_DIR, which beats the file.
        assert_eq!(printed["data_dir"].as_str(), Some("/var/lib/melodico-test"));
    }
    let env = [
        ("MELODICO_CONFIG", file),
        ("MELODICO_LISTEN", "127.0.0.1:7001"),
    ];
    let out = melodico(&["config", "check"], &env);
    assert!(stdout(&out).contains("listen = \"127.0.0.1:7001\""));
    let out = melodico(
        &["--config", "/nonexistent/melodico.toml", "config", "check"],
        &[],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("/nonexistent/melodico.toml: not found or not a file"));
}

#[test]
fn config_check_never_prints_a_secret() {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("oidc-secret");
    fs::write(&secret, "s3cret-from-file").unwrap();
    let env = [
        (
            "MELODICO_OIDC__ISSUER_URL",
            "https://auth.example.org/application/o/melodico/",
        ),
        ("MELODICO_OIDC__CLIENT_ID", "melodico"),
        (
            "MELODICO_OIDC__CLIENT_SECRET_FILE",
            secret.to_str().unwrap(),
        ),
    ];
    let out = melodico(&["config", "check"], &env);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains(secret.to_str().unwrap()));
    assert!(!stdout(&out).contains("s3cret"));
    // From the environment, the secret is accepted and hidden.
    let inline = [
        env[0],
        env[1],
        ("MELODICO_OIDC__CLIENT_SECRET", "s3cret-inline"),
        ("MELODICO_INITIAL_ADMIN__USERNAME", "admin"),
        ("MELODICO_INITIAL_ADMIN__PASSWORD", "s3cret-password"),
        ("MELODICO_MASTER_KEY", "s3cret-master-key"),
    ];
    let out = melodico(&["config", "check"], &inline);
    assert!(out.status.success(), "{}", stderr(&out));
    let printed: toml::Table = stdout(&out).parse().expect("TOML");
    assert_eq!(printed["oidc"]["client_secret"].as_str(), Some("(hidden)"));
    assert_eq!(printed["master_key"].as_str(), Some("(hidden)"));
    assert!(!stdout(&out).contains("s3cret"), "{}", stdout(&out));
    // In the file, it is refused.
    let file = dir.path().join("melodico.toml");
    fs::write(&file, "[oidc]\nclient_secret = \"s3cret-in-file\"\n").unwrap();
    let out = melodico(
        &["--config", file.to_str().unwrap(), "config", "check"],
        &[],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("set MELODICO_OIDC__CLIENT_SECRET or oidc.client_secret_file"),
        "{}",
        stderr(&out)
    );
    assert!(!format!("{}{}", stdout(&out), stderr(&out)).contains("s3cret"));
}

#[test]
fn serve_stops_when_data_dir_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "").unwrap();
    let data_dir = file.join("data");
    let env = [
        ("MELODICO_DATA_DIR", data_dir.to_str().unwrap()),
        ("MELODICO_LISTEN", "127.0.0.1:0"),
    ];
    let out = melodico(&["serve"], &env);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("data_dir: "), "{}", stderr(&out));
}

#[test]
fn serve_stops_when_the_database_cannot_be_opened() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("melodico.db"),
        "not a database\n".repeat(100),
    )
    .unwrap();
    let env = [
        ("MELODICO_DATA_DIR", dir.path().to_str().unwrap()),
        ("MELODICO_LISTEN", "127.0.0.1:0"),
    ];
    let out = melodico(&["serve"], &env);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("database: "), "{}", stderr(&out));
}

#[test]
fn serve_stops_when_the_master_key_file_is_wrong() {
    let dir = tempfile::tempdir().unwrap();
    let key = dir.path().join("master.key");
    fs::write(&key, "too-short-key\n").unwrap();
    let env = [
        ("MELODICO_DATA_DIR", dir.path().to_str().unwrap()),
        ("MELODICO_LISTEN", "127.0.0.1:0"),
        ("MELODICO_MASTER_KEY_FILE", key.to_str().unwrap()),
    ];
    let out = melodico(&["serve"], &env);
    assert_eq!(out.status.code(), Some(1));
    let error = stderr(&out);
    assert!(error.contains("master key: "), "{error}");
    assert!(!error.contains("too-short-key"), "{error}");
}

#[test]
fn config_check_fails_on_an_invalid_value_and_names_it() {
    for (key, value, named) in [
        ("MELODICO_LISTEN", "nowhere", "listen"),
        (
            "MELODICO_PUBLIC_URL",
            "relative",
            "relative url without a base",
        ),
        ("MELODICO_CONFIG", "missing.toml", "missing.toml: not found"),
        ("MELODICO_LOG", "info,=", "log.level"),
    ] {
        let out = melodico(&["config", "check"], &[(key, value)]);
        assert_eq!(out.status.code(), Some(1), "{key}={value}");
        let error = stderr(&out).to_lowercase();
        assert!(error.contains(named), "{key}={value}: {error}");
    }
}

/// The missing key can be the one of a mistyped variable: the error comes with its name, never its value.
#[test]
fn a_wrong_configuration_names_the_unknown_variables_too() {
    let issuer = ("MELODICO_OIDC__ISSUER_URL", "https://auth.example.org/");
    let mistyped = ("MELODICO_OIDC_CLIENT_ID", "s3cret-id");
    for (wrong, named) in [
        (issuer, "client_id"),
        (("MELODICO_LOG", "info,="), "log.level"),
    ] {
        for args in [&["serve"][..], &["config", "check"]] {
            let out = melodico(args, &[wrong, mistyped]);
            assert_eq!(out.status.code(), Some(1), "{args:?}");
            let error = stderr(&out);
            assert!(error.contains(named), "{args:?}: {error}");
            assert_eq!(error.matches(mistyped.0).count(), 1, "{args:?}: {error}");
            assert!(!error.contains(mistyped.1), "{args:?}: {error}");
        }
    }
    // Never in the health check, which a container runs every 30 seconds.
    let error = stderr(&melodico(&["healthcheck"], &[issuer, mistyped]));
    assert!(error.contains("client_id"), "{error}");
    assert!(!error.contains(mistyped.0), "{error}");
}

#[test]
fn healthcheck_fails_when_no_server_listens() {
    // A port that was free a moment ago: nothing listens on it.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let listen = format!("127.0.0.1:{port}");
    let env = [
        ("MELODICO_LISTEN", listen.as_str()),
        ("MELODICO_COLOUR", "red"),
    ];
    let out = melodico(&["healthcheck"], &env);
    assert_eq!(out.status.code(), Some(1));
    // A container runs it every 30 seconds: no warning about the unknown variable.
    assert_eq!(stderr(&out), "");
}

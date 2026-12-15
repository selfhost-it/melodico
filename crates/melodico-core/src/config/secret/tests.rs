//! Secrets in the configuration: from the environment or from files, never from `melodico.toml`.
#![allow(
    clippy::result_large_err,
    reason = "figment::Jail closures return figment::Error"
)]

use figment::Jail;

use crate::config::{Config, Secret};

/// The error of a configuration that must not load.
fn error() -> String {
    Config::load(None).expect_err("an invalid configuration")
}

const OIDC: &str = "[oidc]\nissuer_url = \"https://auth.example.org/application/o/melodico/\"\n\
                    client_id = \"melodico\"\n";

#[test]
fn secrets_in_the_file_are_refused_and_never_repeated() {
    for (file, expected) in [
        (
            "[oidc]\nclient_secret = \"hunter2-file\"\n",
            "oidc.client_secret: secrets are not allowed in the configuration file: set \
             MELODICO_OIDC__CLIENT_SECRET or oidc.client_secret_file",
        ),
        (
            "[initial_admin]\npassword = 12345\n",
            "set MELODICO_INITIAL_ADMIN__PASSWORD or initial_admin.password_file",
        ),
        (
            "master_key = \"hunter2-key\"\n",
            "set MELODICO_MASTER_KEY or master_key_file",
        ),
    ] {
        Jail::expect_with(|jail| {
            jail.set_env("MELODICO_DATA_DIR", "/data");
            // The environment gives the same secret: the file is refused all the same.
            jail.set_env("MELODICO_OIDC__CLIENT_SECRET", "from-env");
            jail.create_file("melodico.toml", file)?;
            let error = error();
            assert!(error.contains(expected), "{error}");
            assert!(
                !error.contains("hunter2") && !error.contains("12345"),
                "{error}"
            );
            Ok(())
        });
    }
    // A syntax error names the place, never the line: it can hold the secret.
    for (file, place) in [
        ("[oidc]\nclient_secret = \"hunter2-unterminated\n", "line 2"),
        (
            "[initial_admin]\npassword = hunter2-unquoted\n",
            "line 2, column 12",
        ),
    ] {
        Jail::expect_with(|jail| {
            jail.set_env("MELODICO_DATA_DIR", "/data");
            jail.create_file("melodico.toml", file)?;
            let error = error();
            assert!(
                error.contains(place) && error.contains("melodico.toml"),
                "{error}"
            );
            assert!(!error.contains("hunter2"), "{error}");
            Ok(())
        });
    }
}

#[test]
fn secrets_from_the_environment_are_text_as_given_and_hidden() {
    Jail::expect_with(|jail| {
        jail.create_file("melodico.toml", OIDC)?;
        jail.set_env("MELODICO_DATA_DIR", "/data");
        jail.set_env("MELODICO_OIDC__CLIENT_SECRET", "0012345");
        jail.set_env("MELODICO_INITIAL_ADMIN__USERNAME", "admin");
        jail.set_env("MELODICO_INITIAL_ADMIN__PASSWORD", r#"["hunter2", 1]"#);
        jail.set_env("MELODICO_MASTER_KEY", "true");
        let config = Config::load(None).expect("a valid configuration");
        let oidc = config.oidc.as_ref().expect("the OIDC settings");
        assert_eq!(oidc.client_secret, Some(Secret::new("0012345")));
        let admin = config.initial_admin.as_ref().expect("the first admin");
        assert_eq!(admin.password, Some(Secret::new(r#"["hunter2", 1]"#)));
        assert_eq!(config.master_key, Some(Secret::new("true")));
        let debug = format!("{config:?}");
        let printed = toml::to_string(&config).expect("the configuration serializes");
        for shown in [debug, printed] {
            assert!(shown.contains("(hidden)"), "{shown}");
            assert!(
                !shown.contains("0012345") && !shown.contains("hunter2"),
                "{shown}"
            );
        }
        Ok(())
    });
}

#[test]
fn an_empty_variable_is_not_set() {
    Jail::expect_with(|jail| {
        jail.set_env("MELODICO_DATA_DIR", "/data");
        jail.set_env("MELODICO_MASTER_KEY", "");
        let config = Config::load(None).expect("a valid configuration");
        assert_eq!(config.master_key, None);
        Ok(())
    });
}

#[test]
fn a_secret_comes_from_one_source() {
    for (variable, file_key, toml) in [
        (
            "MELODICO_MASTER_KEY",
            "master_key_file",
            "master_key_file = \"/k\"\n",
        ),
        (
            "MELODICO_OIDC__CLIENT_SECRET",
            "oidc.client_secret_file",
            "client_secret_file = \"/k\"\n",
        ),
    ] {
        Jail::expect_with(|jail| {
            jail.set_env("MELODICO_DATA_DIR", "/data");
            let file = if variable.contains("OIDC") {
                format!("{OIDC}{toml}")
            } else {
                toml.to_owned()
            };
            jail.create_file("melodico.toml", &file)?;
            jail.set_env(variable, "hunter2");
            let error = error();
            assert!(
                error.contains(&format!("set {variable} or {file_key}, not both")),
                "{error}"
            );
            assert!(!error.contains("hunter2"), "{error}");
            Ok(())
        });
    }
    Jail::expect_with(|jail| {
        jail.set_env("MELODICO_DATA_DIR", "/data");
        jail.create_file("melodico.toml", OIDC)?;
        let error = error();
        assert!(
            error.contains(
                "oidc.client_secret: missing: set MELODICO_OIDC__CLIENT_SECRET or \
                 oidc.client_secret_file"
            ),
            "{error}"
        );
        jail.set_env("MELODICO_INITIAL_ADMIN__USERNAME", "admin");
        jail.set_env("MELODICO_OIDC__CLIENT_SECRET_FILE", "/k");
        assert!(self::error().contains("initial_admin.password: missing"));
        Ok(())
    });
}

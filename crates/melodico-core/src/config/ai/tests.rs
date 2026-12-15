//! The keys of the AI providers: from the environment or from files, never from `melodico.toml`.
#![allow(
    clippy::result_large_err,
    reason = "figment::Jail closures return figment::Error"
)]

use std::path::Path;

use figment::Jail;

use crate::config::{ApiKey, Config, Secret, read_secret};

fn error() -> String {
    Config::load(None).expect_err("an invalid configuration")
}

#[test]
fn every_provider_reads_its_fixed_variable_as_text_and_hides_it() {
    Jail::expect_with(|jail| {
        jail.set_env("MELODICO_DATA_DIR", "/data");
        for (variable, value) in [
            ("MELODICO_AI__OPENAI__API_KEY", "sk-openai-0012"),
            ("MELODICO_AI__GOOGLE__API_KEY", "google-0012"),
            ("MELODICO_AI__ANTHROPIC__API_KEY", "sk-ant-0012"),
            ("MELODICO_AI__XAI__API_KEY", "xai-0012"),
            ("MELODICO_AI__MOONSHOT__API_KEY", "12345"),
            ("MELODICO_AI__OLLAMA__URL", "http://ollama:11434"),
            ("MELODICO_AI__OLLAMA__USERNAME", "melodico"),
            ("MELODICO_AI__OLLAMA__PASSWORD", "ollama-0012"),
        ] {
            jail.set_env(variable, value);
        }
        let config = Config::load(None).expect("a valid configuration");
        let key = |key: &Option<ApiKey>| key.as_ref().and_then(|k| k.api_key.clone());
        assert_eq!(key(&config.ai.openai), Some(Secret::new("sk-openai-0012")));
        assert_eq!(key(&config.ai.google), Some(Secret::new("google-0012")));
        assert_eq!(key(&config.ai.anthropic), Some(Secret::new("sk-ant-0012")));
        assert_eq!(key(&config.ai.xai), Some(Secret::new("xai-0012")));
        // Digits stay text.
        assert_eq!(key(&config.ai.moonshot), Some(Secret::new("12345")));
        let ollama = config.ai.ollama.as_ref().expect("Ollama");
        assert_eq!(
            ollama.url.as_ref().map(url::Url::as_str),
            Some("http://ollama:11434/")
        );
        assert_eq!(ollama.username.as_deref(), Some("melodico"));
        assert_eq!(ollama.password, Some(Secret::new("ollama-0012")));
        let printed = toml::to_string(&config).expect("the configuration serializes");
        for shown in [format!("{config:?}"), printed] {
            assert!(shown.contains("(hidden)"), "{shown}");
            assert!(
                !shown.contains("0012") && !shown.contains("12345"),
                "{shown}"
            );
        }
        Ok(())
    });
}

#[test]
fn without_variables_no_provider_is_configured() {
    Jail::expect_with(|jail| {
        jail.set_env("MELODICO_DATA_DIR", "/data");
        jail.set_env("MELODICO_AI__OPENAI__API_KEY", "");
        let config = Config::load(None).expect("a valid configuration");
        assert!(config.ai.is_empty(), "{:?}", config.ai);
        let printed = toml::to_string(&config).expect("the configuration serializes");
        assert!(!printed.contains("[ai"), "{printed}");
        Ok(())
    });
}

#[test]
fn a_key_in_the_file_is_refused_and_never_repeated() {
    Jail::expect_with(|jail| {
        jail.set_env("MELODICO_DATA_DIR", "/data");
        jail.create_file("melodico.toml", "[ai.openai]\napi_key = \"sk-hunter2\"\n")?;
        let error = error();
        assert!(
            error.contains(
                "ai.openai.api_key: secrets are not allowed in the configuration file: set \
                 MELODICO_AI__OPENAI__API_KEY or ai.openai.api_key_file"
            ),
            "{error}"
        );
        assert!(!error.contains("hunter2"), "{error}");
        Ok(())
    });
}

#[test]
fn a_key_comes_from_one_source() {
    Jail::expect_with(|jail| {
        jail.set_env("MELODICO_DATA_DIR", "/data");
        jail.set_env("MELODICO_AI__ANTHROPIC__API_KEY", "sk-hunter2");
        jail.set_env(
            "MELODICO_AI__ANTHROPIC__API_KEY_FILE",
            "/run/secrets/anthropic",
        );
        let error = error();
        assert!(
            error.contains(
                "set MELODICO_AI__ANTHROPIC__API_KEY or ai.anthropic.api_key_file, not both"
            ),
            "{error}"
        );
        assert!(!error.contains("hunter2"), "{error}");
        Ok(())
    });
}

#[test]
fn ollama_needs_its_url_and_one_kind_of_credentials() {
    for (variables, expected) in [
        (
            &[("MELODICO_AI__OLLAMA__TOKEN", "t")][..],
            "ai.ollama.url: missing: set MELODICO_AI__OLLAMA__URL",
        ),
        (
            &[
                ("MELODICO_AI__OLLAMA__URL", "http://ollama:11434"),
                ("MELODICO_AI__OLLAMA__TOKEN", "t"),
                ("MELODICO_AI__OLLAMA__USERNAME", "u"),
            ][..],
            "ai.ollama: set the token or the username and password, not both",
        ),
        (
            &[
                ("MELODICO_AI__OLLAMA__URL", "http://ollama:11434"),
                ("MELODICO_AI__OLLAMA__USERNAME", "u"),
            ][..],
            "ai.ollama: set both the username and the password",
        ),
    ] {
        Jail::expect_with(|jail| {
            jail.set_env("MELODICO_DATA_DIR", "/data");
            for (variable, value) in variables {
                jail.set_env(variable, value);
            }
            let error = error();
            assert!(error.contains(expected), "{error}");
            Ok(())
        });
    }
}

#[test]
fn a_key_file_is_read_trimmed_and_its_errors_never_show_its_content() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("key");
    std::fs::write(&file, "sk-from-file\n").unwrap();
    let read = read_secret(None, Some(&file), "ai.openai.api_key_file");
    assert_eq!(read, Ok(Some("sk-from-file".to_owned())));
    let value = Secret::new("sk-value");
    assert_eq!(
        read_secret(Some(&value), None, "k"),
        Ok(Some("sk-value".to_owned()))
    );
    assert_eq!(read_secret(None, None, "k"), Ok(None));
    std::fs::write(&file, " \n").unwrap();
    let empty = read_secret(None, Some(&file), "ai.openai.api_key_file").unwrap_err();
    assert!(empty.starts_with("ai.openai.api_key_file: ") && empty.ends_with("is empty"));
    let missing = read_secret(None, Some(Path::new("/nonexistent/key")), "k").unwrap_err();
    assert!(
        missing.starts_with("k: /nonexistent/key: cannot read it: "),
        "{missing}"
    );
}

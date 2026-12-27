#![allow(
    clippy::result_large_err,
    reason = "figment::Jail closures return figment::Error"
)]

use figment::Jail;

use super::unknown_variables;
use crate::config::Config;

/// The error of the configuration with the variable `name`.
fn wrong_variable(name: &str) -> String {
    let mut error = String::new();
    Jail::expect_with(|jail| {
        jail.set_env("MELODICO_DATA_DIR", "/data");
        jail.set_env(name, "s3cret");
        error = Config::load(None).expect_err("an unknown key");
        Ok(())
    });
    error
}

#[test]
fn an_unknown_key_of_a_section_names_its_variable_and_the_keys_there() {
    assert_eq!(
        wrong_variable("MELODICO_LOG__COLOUR"),
        "MELODICO_LOG__COLOUR (log.colour): unknown key; [log] has level and format"
    );
    assert_eq!(
        wrong_variable("MELODICO_JOBS__SCHEDULE"),
        "MELODICO_JOBS__SCHEDULE (jobs.schedule): unknown key; [jobs] has scheduled"
    );
    assert_eq!(
        wrong_variable("MELODICO_AI__OLLAMA__PASS"),
        "MELODICO_AI__OLLAMA__PASS (ai.ollama.pass): unknown key; [ai.ollama] has url, token, \
         token_file, username, password and password_file"
    );
}

#[test]
fn an_unknown_key_of_the_file_names_the_file_as_given() {
    Jail::expect_with(|jail| {
        let file = jail.directory().join("m.toml");
        let wrong = |text: &str| {
            std::fs::write(&file, text).expect("the file");
            Config::load(Some(&file)).expect_err("an unknown key")
        };
        assert_eq!(
            wrong("data_dir = \"/data\"\n[log]\ncolour = \"red\"\n"),
            format!(
                "log.colour ({}): unknown key; [log] has level and format",
                file.display()
            )
        );
        let error = wrong("data_dir = \"/data\"\ncolour = \"red\"\n");
        let start = format!(
            "colour ({}): unknown key; the keys are listen, ",
            file.display()
        );
        assert!(
            error.starts_with(&start) && error.ends_with(", metrics and log"),
            "{error}"
        );
        Ok(())
    });
}

#[test]
fn the_variables_that_set_no_key_are_named_without_their_values() {
    Jail::expect_with(|jail| {
        jail.clear_env();
        for (name, value) in [
            ("MELODICO_CONFIG", "melodico.toml"),
            ("MELODICO_LOG", "debug"),
            ("MELODICO_LOG__FORMAT", "json"),
            ("MELODICO_DATA_DIR", "/data"),
            ("MELODICO_MASTER_KEY", "s3cret"),
            ("MELODICO_AI__OPENAI__API_KEY", "s3cret"),
            ("MELODICO_EMPTY", ""),
            ("OTHER_COLOUR", "red"),
        ] {
            jail.set_env(name, value);
        }
        assert_eq!(unknown_variables(), None);
        jail.set_env("MELODICO_PUBLICURL", "s3cret");
        jail.set_env("MELODICO_COLOUR", "s3cret");
        assert_eq!(
            unknown_variables().as_deref(),
            Some("unknown environment variables, ignored: MELODICO_COLOUR, MELODICO_PUBLICURL")
        );
        Ok(())
    });
}

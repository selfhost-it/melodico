//! The keys of the AI providers never show in the printed configuration or in the logs.

mod serve;

use std::process::Command;

use serve::Server;

const KEY: &str = "sk-never-shown-0042";

#[test]
fn config_check_hides_the_keys() {
    let out = Command::new(env!("CARGO_BIN_EXE_melodico"))
        .args(["config", "check"])
        .env_remove("MELODICO_CONFIG")
        .env("MELODICO_DATA_DIR", "/var/lib/melodico-test")
        .env("MELODICO_AI__OPENAI__API_KEY", KEY)
        .env("MELODICO_AI__OLLAMA__URL", "http://ollama:11434")
        .env("MELODICO_AI__OLLAMA__TOKEN", KEY)
        .output()
        .expect("run melodico");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{stdout}");
    assert!(
        stdout.contains("[ai.openai]") && stdout.contains("(hidden)"),
        "{stdout}"
    );
    assert!(!stdout.contains(KEY), "{stdout}");
}

#[test]
fn serve_never_logs_the_keys() {
    let mut server = Server::start(&[("MELODICO_AI__ANTHROPIC__API_KEY", KEY)]);
    assert!(server.stop().success());
    let logs = server.logs();
    assert!(logs.contains("listening"), "{logs}");
    assert!(!logs.contains(KEY), "{logs}");
}

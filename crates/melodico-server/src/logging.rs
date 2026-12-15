//! Structured logs on stderr with `tracing`, as text or JSON lines.

use std::io::IsTerminal;

use melodico_core::config::{Log, LogFormat};
use tracing_subscriber::EnvFilter;

/// Starts logging; the error names the key of a filter that does not parse.
pub fn init(log: &Log) -> Result<(), String> {
    let filter = filter(log)?;
    let logs = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(std::io::stderr().is_terminal())
        .with_writer(std::io::stderr);
    let started = match log.format {
        LogFormat::Text => logs.try_init(),
        LogFormat::Json => logs.json().try_init(),
    };
    started.map_err(|e| e.to_string())?;
    // A panic is a log line too, in the format of the others and with the span of its request.
    std::panic::set_hook(Box::new(|panic| tracing::error!(%panic, "panic")));
    Ok(())
}

/// The filter of `log.level`.
pub fn filter(log: &Log) -> Result<EnvFilter, String> {
    EnvFilter::try_new(&log.level).map_err(|e| format!("log.level '{}': {e}", log.level))
}

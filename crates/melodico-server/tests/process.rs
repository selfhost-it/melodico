//! `melodico serve` as a process: health check, logs and SIGTERM.

mod serve;

use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::thread::sleep;
use std::time::{Duration, Instant};

use serve::{Server, healthcheck};

/// Runs `melodico serve` with logs in `format` and a music folder that does not exist until it
/// answers the health check, stops it with SIGTERM, checks that it exits 0 within 10 s and goes
/// silent, and returns its logs.
fn serve_and_stop(format: &str) -> String {
    let mut server = Server::start(&[("MELODICO_LOG__FORMAT", format)]);
    let status = server.stop();
    assert!(status.success(), "{status}");
    assert_eq!(
        healthcheck(&server.listen),
        1,
        "nothing answers once stopped"
    );
    let data_dir = server.data_dir.path();
    let db = std::fs::metadata(data_dir.join("melodico.db")).expect("the database");
    assert_eq!(
        db.permissions().mode() & 0o777,
        0o600,
        "melodico.db is open to others"
    );
    assert!(
        data_dir.join("playlists/covers").is_dir(),
        "no data_dir layout"
    );
    let key = std::fs::metadata(data_dir.join("secrets/master.key")).expect("the key");
    assert_eq!(
        key.permissions().mode() & 0o777,
        0o600,
        "master.key is open to others"
    );
    server.logs()
}

#[test]
fn serve_logs_valid_json_lines_and_stops_on_sigterm() {
    let logs = serve_and_stop("json");
    let messages: Vec<String> = logs
        .lines()
        .map(|line| {
            let entry: serde_json::Value =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
            entry["fields"]["message"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    for expected in ["listening", "shutting down", "stopped"] {
        assert!(
            messages.iter().any(|m| m == expected),
            "no '{expected}' in {messages:?}"
        );
    }
    assert!(
        messages
            .iter()
            .any(|m| m.contains("include this file in your backups")),
        "{messages:?}"
    );
}

#[test]
fn text_logs_have_no_colour_codes_outside_a_terminal() {
    let logs = serve_and_stop("text");
    assert!(logs.contains("listening"), "{logs}");
    assert!(
        logs.contains("WARN") && logs.contains("music_dir: "),
        "{logs}"
    );
    assert!(logs.contains("public_url is not https"), "{logs}");
    assert!(!logs.contains('\x1b'), "{logs:?}");
}

/// One warning names the variables that set no key, without their values: a mistyped one can hold a secret.
#[test]
fn unknown_variables_are_named_in_one_warning() {
    let mut server = Server::start(&[
        ("MELODICO_COLOUR", "s3cret-red"),
        ("MELODICO_PUBLICURL", "s3cret-url"),
        ("MELODICO_EMPTY", ""),
    ]);
    assert!(server.stop().success());
    let logs = server.logs();
    let named: Vec<&str> = logs
        .lines()
        .filter(|line| line.contains("MELODICO_COLOUR") || line.contains("MELODICO_PUBLICURL"))
        .collect();
    let [line] = named[..] else {
        panic!("not one line: {logs}")
    };
    assert!(
        ["WARN", "MELODICO_COLOUR", "MELODICO_PUBLICURL"]
            .iter()
            .all(|text| line.contains(text)),
        "{line}"
    );
    assert!(!logs.contains("s3cret"), "{logs}");
    assert!(!logs.contains("MELODICO_EMPTY"), "{logs}");
}

/// the signal handlers are there before the port opens, so a SIGTERM at once stops the
/// server cleanly instead of killing it.
#[test]
fn a_sigterm_as_soon_as_the_port_opens_stops_cleanly() {
    let mut server = Server::spawn(&[]);
    let start = Instant::now();
    while TcpStream::connect(&server.listen).is_err() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the server did not listen"
        );
        sleep(Duration::from_millis(5));
    }
    let status = server.stop();
    assert!(status.success(), "{status}");
}

/// Linux routes all of 127/8 locally. A check against 127.0.0.1 alone would miss this server.
#[cfg(target_os = "linux")]
#[test]
fn healthcheck_follows_the_configured_listener() {
    let listen = std::net::TcpListener::bind("127.0.0.2:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .to_string();
    let mut server = Server::start(&[("MELODICO_LISTEN", &listen)]);
    assert!(server.stop().success());
}

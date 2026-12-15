//! `melodico serve` at its first starts: the setup code in the log at every start without an admin,
//! or the admin preset from a file.

mod serve;

use serve::Server;

/// Starts and stops `melodico serve` on `data_dir` with `env`; its logs.
fn start_and_stop(data_dir: &str, env: &[(&str, &str)]) -> String {
    let mut env = env.to_vec();
    env.push(("MELODICO_DATA_DIR", data_dir));
    let mut server = Server::start(&env);
    assert!(server.stop().success());
    server.logs()
}

/// The setup code in `logs`, if any.
fn setup_code(logs: &str) -> Option<String> {
    let (_, after) = logs.split_once("Setup code: ")?;
    Some(after.chars().take(9).collect())
}

#[test]
fn every_start_without_an_admin_logs_a_new_setup_code() {
    let data_dir = tempfile::tempdir().unwrap();
    let data = data_dir.path().to_str().unwrap();
    let first = start_and_stop(data, &[]);
    let second = start_and_stop(data, &[]);
    let (first, second) = (setup_code(&first).unwrap(), setup_code(&second).unwrap());
    assert_eq!((first.len(), first.as_bytes()[4]), (9, b'-'), "{first}");
    assert_ne!(first, second);
}

#[test]
fn a_preset_admin_is_created_once_and_the_log_has_no_setup_code() {
    let data_dir = tempfile::tempdir().unwrap();
    let file = data_dir.path().join("admin-password");
    std::fs::write(&file, "correct horse battery\n").unwrap();
    let env = [
        ("MELODICO_INITIAL_ADMIN__USERNAME", "admin"),
        (
            "MELODICO_INITIAL_ADMIN__PASSWORD_FILE",
            file.to_str().unwrap(),
        ),
    ];
    let data = data_dir.path().join("data");
    let data = data.to_str().unwrap();
    let first = start_and_stop(data, &env);
    assert!(
        first.contains("initial_admin: created the first admin"),
        "{first}"
    );
    let second = start_and_stop(data, &env);
    assert!(
        second.contains("initial_admin: the user exists, nothing changed"),
        "{second}"
    );
    assert_eq!((setup_code(&first), setup_code(&second)), (None, None));
    assert!(!first.contains("correct horse"), "{first}");
}

#[test]
fn a_missing_password_file_stops_the_start() {
    let data_dir = tempfile::tempdir().unwrap();
    let missing = data_dir.path().join("missing");
    let mut server = Server::spawn(&[
        ("MELODICO_INITIAL_ADMIN__USERNAME", "admin"),
        (
            "MELODICO_INITIAL_ADMIN__PASSWORD_FILE",
            missing.to_str().unwrap(),
        ),
    ]);
    let status = server.child.wait().unwrap();
    assert_eq!(status.code(), Some(1));
    let logs = server.logs();
    let expected = format!(
        "initial_admin.password_file: {}: cannot read it",
        missing.display()
    );
    assert!(logs.contains(&expected), "{logs}");
}

//! The logs of `melodico serve` at the level `trace`: the password of a user, the
//! cookie of a session, the key of an app and the master key never appear in them, whatever the
//! requests that carry them: a sign-in, the parameters of the apps on `/rest`, wrong attempts.

mod serve;

use serde_json::{Value, json};
use serve::Server;

const PASSWORD: &str = "CavalloCorretto-Batteria-42";
const WRONG_KEY: &str = "ChiaveSbagliata-Segreta-77";
const WRONG_PASSWORD: &str = "PasswordSbagliata-Segreta-88";

#[tokio::test(flavor = "multi_thread")]
async fn secrets_never_reach_the_logs() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("admin-password");
    std::fs::write(&file, format!("{PASSWORD}\n")).unwrap();
    let mut server = Server::spawn(&[
        ("MELODICO_LOG", "trace"),
        ("MELODICO_INITIAL_ADMIN__USERNAME", "admin"),
        (
            "MELODICO_INITIAL_ADMIN__PASSWORD_FILE",
            file.to_str().unwrap(),
        ),
    ]);
    // At the level trace the logs would fill the pipe before the server listens: read them now.
    let mut stderr = server.child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut logs = String::new();
        std::io::Read::read_to_string(&mut stderr, &mut logs).unwrap();
        logs
    });
    let start = std::time::Instant::now();
    while !server.healthy() {
        assert!(start.elapsed().as_secs() < 30, "the server did not start");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    melodico_providers::install_crypto_provider();
    let client = reqwest::Client::builder()
        .cookie_store(true)
        .no_proxy()
        .build()
        .unwrap();
    let base = format!("http://{}", server.listen);
    let login = |password: &'static str| {
        client
            .post(format!("{base}/api/auth/login"))
            .header("sec-fetch-site", "same-origin")
            .json(&json!({ "username": "admin", "password": password }))
            .send()
    };
    assert_eq!(login(WRONG_PASSWORD).await.unwrap().status(), 401);
    let signed_in = login(PASSWORD).await.unwrap();
    assert!(signed_in.status().is_success(), "{}", signed_in.status());
    let cookie = signed_in.headers()["set-cookie"].to_str().unwrap();
    let (_, session) = cookie.split(';').next().unwrap().split_once('=').unwrap();
    let session = session.to_owned();
    let created: Value = client
        .post(format!("{base}/api/me/app-keys"))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "name": "Telefono" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let key = created["key"].as_str().unwrap().to_owned();
    let encoded = hex::encode(&key);
    for credentials in [
        format!("apiKey={key}"),
        format!("u=admin&p={key}"),
        format!("u=admin&p=enc:{encoded}"),
        format!("apiKey={WRONG_KEY}"),
        format!("u=admin&p={PASSWORD}"),
    ] {
        let url = format!("{base}/rest/ping?v=1.16.1&c=Prova&f=json&{credentials}");
        assert_eq!(client.get(url).send().await.unwrap().status(), 200);
    }
    assert!(server.stop().success());
    let logs = reader.join().unwrap();
    assert!(
        logs.contains("TRACE") || logs.contains("DEBUG"),
        "not at the level trace: {logs}"
    );
    let master = std::fs::read(server.data_dir.path().join("secrets/master.key")).unwrap();
    let master = match std::str::from_utf8(&master) {
        Ok(text) if text.trim().len() >= 32 => text.trim().to_owned(),
        _ => hex::encode(&master),
    };
    for (name, secret) in [
        ("the password", PASSWORD),
        ("a wrong password", WRONG_PASSWORD),
        ("the session", &session),
        ("the key of the app", &key),
        ("the key in hex", &encoded),
        ("a wrong key", WRONG_KEY),
        ("the master key", &master),
    ] {
        assert!(!logs.contains(secret), "{name} is in the logs");
    }
}

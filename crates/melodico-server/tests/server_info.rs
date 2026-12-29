//! `GET /api/server/info`: the version, whether the server is a secure context, transcodes and
//! waits for its first admin and its address for everyone, the features on once signed in and, for
//! an admin, what the
//! configuration sets.

mod common;

use common::TestApp;
use melodico_server::Site;
use melodico_server::setup::Setup;
use serde_json::{Value, json};

#[tokio::test]
async fn only_an_https_public_url_is_a_secure_context() {
    for (public_url, secure) in [
        (None, false),
        (Some("http://melodico.lan:4747"), false),
        (Some("https://musica.example.org"), true),
    ] {
        let site = Site {
            public_url: public_url.map(|url| url.parse().unwrap()),
            ..Site::default()
        };
        assert_eq!(site.secure_context(), secure, "{public_url:?}");
        let app = TestApp::start_with(site).await;
        let response = app.get("/api/server/info").await;
        assert_eq!(response.status(), 200, "{public_url:?}");
        let info: Value = response.json().await.unwrap();
        assert_eq!(
            info,
            json!({
                "secure_context": secure,
                "oidc": null,
                "transcoding": true,
                "public_url": public_url,
                "version": env!("CARGO_PKG_VERSION"),
                "features": null,
                "needs_setup": false,
                "admin": null,
            }),
            "{public_url:?}"
        );
        app.stop().await;
    }
}

#[tokio::test]
async fn the_sign_in_page_learns_that_the_first_admin_is_missing() {
    let app = TestApp::start_full(Site::default(), Setup::with_code("ABCD-EFGH")).await;
    let info: Value = app.get("/api/server/info").await.json().await.unwrap();
    assert_eq!(info["needs_setup"], true);
    app.stop().await;
}

async fn info(app: &TestApp, client: &reqwest::Client) -> Value {
    get(app, client, "/api/server/info").await
}

async fn get(app: &TestApp, client: &reqwest::Client, path: &str) -> Value {
    let response = client.get(app.url(path)).send().await.unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

#[tokio::test]
async fn an_admin_sees_the_configuration_and_the_folders() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    let walked = get(&app, &admin, "/api/server/info?data_used=true").await;
    assert!(
        walked["admin"]["data_used"].as_u64().unwrap() > 0,
        "{walked}"
    );
    let seen = info(&app, &admin).await["admin"].clone();
    let boot_id = walked["admin"]["boot_id"].as_str().unwrap();
    assert_ne!(boot_id, "");
    let music = app.music_dir().display().to_string();
    let data = app.data_dir().display().to_string();
    assert_eq!(
        seen,
        json!({
            // The music folder of the test app holds nothing.
            "music_dir": { "path": music, "state": "empty" },
            "audiobooks_dir": null,
            "lyrics_dir": null,
            "data_dir": { "path": data, "state": "readable" },
            "data_used": null,
            "watcher": "starting",
            "ffmpeg_path": "ffmpeg",
            "encoders": ["libmp3lame", "libopus"],
            "metrics": null,
            "oidc": null,
            "backups": {"latest": null, "count": 0},
            "boot_id": boot_id,
            "restored_from": null,
            "last_backup": null,
            "last_export": null,
        })
    );

    std::fs::remove_dir(app.music_dir()).unwrap();
    sqlx::query(
        "INSERT INTO jobs (kind, state, finished_at, triggered_by)
         VALUES ('backup', 'done', 1765000000, 'schedule'), ('backup', 'failed', 1765100000, 'schedule')",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let seen = info(&app, &admin).await["admin"].clone();
    assert_eq!(seen["music_dir"]["state"], "not_found");
    assert_eq!(
        seen["last_backup"], 1_765_000_000,
        "the last that ended well"
    );

    let (_, user) = app.user("giulia", "user").await;
    let theirs = info(&app, &user).await;
    assert_eq!(theirs["admin"], Value::Null);
    assert_eq!(theirs["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        theirs["features"],
        json!({ "audiobooks": false, "deezer": true, "openlibrary":true, "radio": false, "ai": false, "ai_cover": false, "lyrics_auto": false })
    );
    app.stop().await;
}

#[tokio::test]
async fn admins_see_the_oidc_issuer_and_client_id_only() {
    use common::idp::{CLIENT_ID, CLIENT_SECRET, Idp};
    let idp = Idp::start().await;
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let (_, admin) = app.user("admin", "admin").await;
    let seen = info(&app, &admin).await;
    assert!(!seen.to_string().contains(CLIENT_SECRET));
    assert_eq!(
        seen["admin"]["oidc"],
        json!({"issuer_url": idp.issuer, "client_id": CLIENT_ID})
    );
    app.stop().await;
}

#[tokio::test]
async fn a_finished_backup_appears_in_server_info() {
    use std::time::Duration;
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    let response = admin
        .post(app.url("/api/admin/backup"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 202);
    tokio::time::timeout(Duration::from_secs(10), async {
        while info(&app, &admin).await["admin"]["last_backup"].is_null() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    let dir = app.data_dir().join("backups");
    for name in ["pre-migration-1.db", "melodico-20301201-0400.db.part"] {
        std::fs::write(dir.join(name), b"").unwrap();
    }
    let seen = info(&app, &admin).await;
    let backups = &seen["admin"]["backups"];
    assert_eq!(backups["count"], 1);
    let latest = &backups["latest"];
    assert!(dir.join(latest["file"].as_str().unwrap()).is_file());
    assert!(latest["at"].as_i64().unwrap() > 0);
    app.stop().await;
}

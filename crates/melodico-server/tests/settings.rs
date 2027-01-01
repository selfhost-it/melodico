//! `GET` and `PUT /api/admin/settings`: only admins, validated, stored where their readers look,
//! announced with `settings.changed`.

mod common;
#[path = "settings/storage.rs"]
mod storage;

use std::time::Duration;

use common::{Launch, TestApp};
use melodico_core::jobs::schedule::{self, Schedule};
use serde_json::{Value, json};

async fn put(app: &TestApp, client: &reqwest::Client, body: &Value) -> reqwest::Response {
    client
        .put(app.url("/api/admin/settings"))
        .header("sec-fetch-site", "same-origin")
        .json(body)
        .send()
        .await
        .unwrap()
}

async fn get(app: &TestApp, client: &reqwest::Client) -> Value {
    let response = client
        .get(app.url("/api/admin/settings"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

fn defaults() -> Value {
    json!({
        "library": { "scan_time": "04:00", "watch": true, "missing_days": 365 },
        "backup": { "time": "03:30", "keep": 7 },
        "deezer": { "enabled": true },
        "openlibrary":{"enabled":true},
        "lyrics": { "mode": "automatic" },
        "storage": {
            "music": {
                "metadata":"data","covers":"data","lyrics":"data",
                "artist_metadata":"data","artist_photos":"data"
            },
            "audiobooks":{"metadata":"data","covers":"data"}
        },
        "radio": { "weekday": "sunday", "time": "05:00" },
        "ai": { "user_text": 50, "user_images": 10, "server_text": 500, "server_images": 100 },
    })
}

#[tokio::test]
async fn only_an_admin_reads_and_changes_the_settings() {
    let app = TestApp::start().await;
    let (_, user) = app.user("giulia", "user").await;
    let anonymous = app
        .client
        .get(app.url("/api/admin/settings"))
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 401);
    let theirs = user
        .get(app.url("/api/admin/settings"))
        .send()
        .await
        .unwrap();
    assert_eq!(theirs.status(), 403);
    let change = json!({ "deezer": { "enabled": false } });
    assert_eq!(put(&app, &app.client, &change).await.status(), 401);
    let refused = put(&app, &user, &change).await;
    assert_eq!(refused.status(), 403);
    let error: Value = refused.json().await.unwrap();
    assert_eq!(error["error"]["code"], "forbidden");
    let (_, admin) = app.user("admin", "admin").await;
    assert_eq!(get(&app, &admin).await, defaults());
    app.stop().await;
}

#[tokio::test]
async fn a_change_is_saved_where_the_jobs_read_it_and_announced() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    let mut events = app.events.subscribe();
    let change = json!({
        "library": { "scan_time": "02:15", "watch": false, "missing_days": 0 },
        "deezer": { "enabled": false },
        "openlibrary":{"enabled":false},
    });
    let response = put(&app, &admin, &change).await;
    assert_eq!(response.status(), 200);
    let mut expected = defaults();
    expected["library"] = change["library"].clone();
    expected["deezer"] = change["deezer"].clone();
    expected["openlibrary"] = change["openlibrary"].clone();
    assert_eq!(response.json::<Value>().await.unwrap(), expected);
    assert_eq!(get(&app, &admin).await, expected);

    let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.name, "settings.changed");
    assert_eq!(
        &*event.data,
        r#"{"sections":["library","deezer","openlibrary"]}"#
    );

    // The readers of the scheduler, the scan, the watcher and Deezer see the change.
    assert_eq!(
        schedule::current(&app.db, "schedule.scan").await,
        Some(Schedule::Daily(jiff::civil::time(2, 15, 0, 0)))
    );
    let mut connection = app.db.read().acquire().await.unwrap();
    assert_eq!(
        melodico_scanner::cleanup::missing_days(&mut connection)
            .await
            .unwrap(),
        0
    );
    drop(connection);
    assert!(!melodico_scanner::watch::enabled(&app.db).await);
    assert!(!melodico_providers::deezer::enabled(&app.db).await);
    let info: Value = admin
        .get(app.url("/api/server/info"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["features"]["deezer"], false);
    assert_eq!(info["features"]["openlibrary"], false);

    let radio = json!({ "radio": { "weekday": "friday", "time": "23:45" } });
    assert_eq!(put(&app, &admin, &radio).await.status(), 200);
    assert_eq!(get(&app, &admin).await["radio"], radio["radio"]);
    app.stop().await;
}

#[tokio::test]
async fn invalid_values_are_refused_and_change_nothing() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    for bad in [
        json!({ "backup": { "time": "24:00", "keep": 7 } }),
        json!({ "backup": { "time": "3:30", "keep": 7 } }),
        json!({ "backup": { "time": "03:30", "keep": 0 } }),
        json!({ "backup": { "time": "03:30", "keep": -1 } }),
        json!({ "backup": { "time": "03:30" } }),
        json!({ "library": { "scan_time": "04:00", "watch": true, "missing_days": 3651 } }),
        json!({ "radio": { "weekday": "someday", "time": "05:00" } }),
        json!({ "deezer": { "enabled": "yes" } }),
        json!({ "lyrics": { "mode": "always" } }),
        json!({ "lyrics": { "mode": "automatic", "storage": "album" } }),
        json!({ "lyrics": { "mode": "off", "storage": "music" } }),
        json!({ "lyrics": { "mode": "off", "storage": "album", "path": "/tmp" } }),
        json!({ "deezer": { "enabled": false }, "lyrics": { "mode": "on_demand", "storage": "external" } }),
        json!({ "ai": { "user_text": 100_001, "user_images": 0, "server_text": 0, "server_images": 0 } }),
        json!({ "ai": { "user_text": 5 } }),
        json!({ "theme": { "dark": true } }),
        // The valid section is not saved either.
        json!({ "deezer": { "enabled": false }, "backup": { "time": "99:99", "keep": 7 } }),
    ] {
        let response = put(&app, &admin, &bad).await;
        assert_eq!(response.status(), 422, "{bad}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["code"], "invalid_request", "{bad}");
    }
    assert_eq!(get(&app, &admin).await, defaults(), "nothing changed");
    app.stop().await;
}

#[tokio::test]
async fn lyrics_start_on_playback_and_the_legacy_mirror_is_read_only() {
    let root = tempfile::tempdir().unwrap();
    let app = TestApp::launch(Launch {
        lyrics_dir: Some(root.path().to_owned()),
        ..Launch::default()
    })
    .await;
    let (_, admin) = app.user("admin", "admin").await;
    let (_, listener) = app.user("lia", "user").await;
    let info = async |client: &reqwest::Client| {
        client
            .get(app.url("/api/server/info"))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()
    };
    assert_eq!(
        info(&admin).await["admin"]["lyrics_dir"],
        json!(root.path())
    );
    assert!(info(&listener).await["admin"].is_null());
    assert_eq!(info(&listener).await["features"]["lyrics_auto"], true);
    let invalid = json!({"lyrics":{"mode":"off","storage":"external"}});
    assert_eq!(put(&app, &admin, &invalid).await.status(), 422);
    assert_eq!(get(&app, &admin).await, defaults());
    for mode in ["on_demand", "automatic", "off"] {
        let change = json!({"lyrics": {"mode": mode}});
        assert_eq!(put(&app, &listener, &change).await.status(), 403);
        let mut events = app.events.subscribe();
        let saved = put(&app, &admin, &change).await;
        assert_eq!(saved.status(), 200);
        assert_eq!(
            saved.json::<Value>().await.unwrap()["lyrics"],
            change["lyrics"]
        );
        let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(event.name, "settings.changed");
        assert_eq!(&*event.data, r#"{"sections":["lyrics"]}"#);
        assert_eq!(get(&app, &admin).await["lyrics"], change["lyrics"]);
        assert_eq!(
            info(&listener).await["features"]["lyrics_auto"],
            mode == "automatic"
        );
    }
    // A server upgraded from an implicit local-only choice has no saved value.
    sqlx::query("DELETE FROM settings WHERE key='lyrics.mode'")
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(get(&app, &admin).await["lyrics"]["mode"], "off");
    assert_eq!(info(&listener).await["features"]["lyrics_auto"], false);

    // An incomplete value left by a manual edit cannot enable requests or library writes.
    melodico_core::settings::save(
        &app.db,
        &[("lyrics.mode", r#"{"mode":"automatic"}"#.into())],
    )
    .await
    .unwrap();
    assert_eq!(get(&app, &admin).await["lyrics"], json!({"mode":"off"}));
    assert_eq!(info(&listener).await["features"]["lyrics_auto"], false);
    app.stop().await;
}

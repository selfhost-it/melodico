//! Offline inventory and publication, from the administrator's HTTP interface.
mod common;
#[path = "transfer/covers.rs"]
mod covers;
#[path = "transfer/recovery.rs"]
mod recovery;

use common::{TestApp, http::send_json};
use reqwest::Method;
use serde_json::{Value, json};
use std::fs;
use synthlib::catalog::Tags;
use synthlib::format::{self, Tone};

const PREVIEW: &str = "/api/admin/library/transfer/preview";
const SETTINGS: &str = "/api/admin/settings";

async fn music(app: &TestApp) {
    for (i, name) in ["Set/CD1/01.flac", "Set/CD2/01.flac", "Solo/01.flac"]
        .iter()
        .enumerate()
    {
        let path = app.music_dir().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        format::encode(
            format::by_name("flac-16-44").unwrap(),
            Tone {
                frequency: 330 + 40 * u32::try_from(i).unwrap(),
                seconds: 1,
            },
            &path,
        )
        .unwrap();
        synthlib::tags::write(
            &path,
            &Tags {
                title: Some(format!("Tone {i}")),
                artist: Some("Example".into()),
                album: Some(name.split('/').next().unwrap().into()),
                ..Tags::default()
            },
            None,
        )
        .unwrap();
    }
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    sqlx::raw_sql(r#"
        UPDATE artists SET image_ref='99';
        INSERT INTO track_lyrics(track_id,fingerprint,body)
          SELECT id,fingerprint,CASE WHEN path LIKE '%CD1%' THEN '[{"start":null,"value":"Example"}]' END
          FROM tracks WHERE path LIKE 'Set/%';
    "#).execute(app.db.write()).await.unwrap();
    let archive = app.data_dir().join("deezer/artists");
    fs::create_dir_all(&archive).unwrap();
    let image = image::RgbImage::from_pixel(32, 32, image::Rgb([42, 114, 125]));
    image.save(archive.join("99.jpg")).unwrap();
}

fn all() -> Value {
    json!({"music":{"metadata":"album","covers":"album","lyrics":"album"}})
}

#[tokio::test]
async fn preview_is_read_only_scoped_and_counts_files_once() {
    let app = TestApp::start().await;
    music(&app).await;
    let (id, admin) = app.user("ada", "admin").await;
    let (_, listener) = app.user("lyra", "listener").await;
    let root = app.music_dir();
    let stamp = || fs::metadata(root.join("Set")).unwrap().modified().unwrap();
    let before = stamp();
    let preview = || send_json(&app, &admin, Method::POST, PREVIEW, Some(all()));
    let (status, report) = preview().await;
    assert_eq!(status, 200, "{report}");
    assert_eq!(preview().await.1, report);
    assert_eq!(report[0]["counts"]["available"], 2);
    assert_eq!(report[1]["counts"]["available"], 2);
    assert_eq!(
        report[1]["counts"]["bytes"],
        2 * fs::metadata(app.data_dir().join("deezer/artists/99.jpg"))
            .unwrap()
            .len()
    );
    assert_eq!(report[2]["counts"]["available"], 1);
    assert_eq!(report[2]["counts"]["instrumental"], 1);
    assert_eq!(report[2]["counts"]["missing"], 1);
    assert_eq!(stamp(), before);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM album_documents")
            .fetch_one(app.db.read())
            .await
            .unwrap(),
        0
    );
    fs::copy(
        app.data_dir().join("deezer/artists/99.jpg"),
        root.join("Set/artist.jpg"),
    )
    .unwrap();
    fs::write(root.join("Solo/artist.jpg"), "personal").unwrap();
    let (status, _) = send_json(
        &app,
        &admin,
        Method::PUT,
        SETTINGS,
        Some(json!({"storage":{"music":{"lyrics":"album"}}})),
    )
    .await;
    assert_eq!(status, 200);
    let (_, report) = preview().await;
    assert_eq!(report.as_array().unwrap().len(), 2);
    assert_eq!(report[1]["counts"]["bytes"], 0);
    assert_eq!(report[1]["counts"]["matching"], 1);
    assert_eq!(report[1]["counts"]["conflicts"], 1);
    assert_eq!(
        send_json(&app, &listener, Method::POST, PREVIEW, Some(all()))
            .await
            .0,
        403
    );
    sqlx::query("UPDATE users SET lib_music=0 WHERE id=?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(preview().await.0, 403);
    app.stop().await;
}

const TRANSFER: &str = "/api/admin/library/transfer";

async fn wait(app: &TestApp, admin: &reqwest::Client) -> Value {
    tokio::time::timeout(std::time::Duration::from_secs(8), async {
        loop {
            let (status, result) = send_json(app, admin, Method::GET, TRANSFER, None).await;
            assert_eq!(status, 200, "{result}");
            if result["last"]["state"] != "running" {
                return result["last"].clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap()
}

async fn start(app: &TestApp, admin: &reqwest::Client, storage: Value) -> u16 {
    send_json(
        app,
        admin,
        Method::PUT,
        SETTINGS,
        Some(json!({"storage":storage,"export_existing":true})),
    )
    .await
    .0
}

#[tokio::test]
async fn export_is_offline_create_only_and_can_only_start_on_a_transition() {
    let app = TestApp::start().await;
    music(&app).await;
    let (id, admin) = app.user("ada", "admin").await;
    let (_, listener) = app.user("mark", "listener").await;
    let root = app.music_dir();
    let personal = root.join("Solo/melodico.json");
    fs::write(&personal, "personal").unwrap();
    let mut events = app.events.subscribe();
    assert_eq!(start(&app, &listener, all()).await, 403);
    assert_eq!(start(&app, &admin, all()).await, 200);
    let status = wait(&app, &admin).await;
    assert_eq!(status["state"], "done", "{status}");
    assert_eq!(status["written"], 4);
    assert_eq!(status["kept"], 1);
    assert_eq!(status["failed"], 0);
    assert_eq!(fs::read_to_string(&personal).unwrap(), "personal");
    let bytes = fs::read(root.join("Set/melodico.json")).unwrap();
    let doc = melodico_core::collection::read_album(&bytes).unwrap();
    assert_eq!(doc["album"]["title"]["source"], "tags");
    assert_eq!(doc["artist"]["photo"]["path"], "artist.jpg");
    // A legacy archive carries no evidence of when the photo was chosen.
    assert!(doc["artist"]["photo"].get("updatedAt").is_none());
    assert_eq!(doc["tracks"][0]["lyrics"]["plain"], "CD1/01.txt");
    assert_eq!(doc["tracks"][1]["lyrics"]["instrumental"], true);
    assert_eq!(doc["tracks"][0]["title"]["source"], "tags");
    assert!(
        !doc.to_string()
            .contains(&root.to_string_lossy().to_string())
    );
    assert_eq!(start(&app, &admin, all()).await, 409);
    assert_eq!(
        send_json(&app, &listener, Method::GET, TRANSFER, None)
            .await
            .0,
        403
    );
    while let Ok(event) = events.try_recv() {
        assert!(!event.data.contains("Solo"));
        assert!(!event.data.contains("Set/"));
        assert!(!event.data.contains("written"));
    }
    let (_, access) = send_json(&app, &admin, Method::GET, "/api/admin/library/access", None).await;
    assert_eq!(access[0]["saves"]["done"], 4, "{access}");
    sqlx::query("UPDATE users SET lib_music=0 WHERE id=?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(
        send_json(&app, &admin, Method::GET, TRANSFER, None).await.0,
        403
    );
    assert_eq!(
        start(&app, &admin, json!({"music":{"covers":"data"}})).await,
        403
    );
    app.stop().await;
}

#[tokio::test]
async fn interruption_resumes_only_approved_categories_and_cannot_reenable_retired_work() {
    let app = TestApp::start().await;
    music(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    let first = sqlx::query_scalar("SELECT min(id) FROM albums")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    let guard = melodico_scanner::sync::lock(first).await;
    let storage = json!({"music":{"metadata":"album","covers":"album"}});
    assert_eq!(start(&app, &admin, storage.clone()).await, 200);
    let (_, running) = send_json(&app, &admin, Method::GET, TRANSFER, None).await;
    let id = running["last"]["id"].clone();
    assert_eq!(
        start(&app, &admin, json!({"music":{"lyrics":"album"}})).await,
        409
    );
    let control = |action: &str| {
        send_json(
            &app,
            &admin,
            Method::POST,
            TRANSFER,
            Some(json!({"action":action,"job_id":id})),
        )
    };
    assert_eq!(control("stop").await.0, 204);
    drop(guard);
    let stopped = wait(&app, &admin).await;
    assert_eq!(stopped["state"], "cancelled");
    for dest in ["data", "album"] {
        let body = json!({"storage":{"music":{"metadata":dest}}});
        assert_eq!(
            send_json(&app, &admin, Method::PUT, SETTINGS, Some(body))
                .await
                .0,
            200
        );
    }
    assert_eq!(control("resume").await.0, 204);
    assert_eq!(control("stop").await.0, 409);
    let done = wait(&app, &admin).await;
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(done["written"], 2);
    assert!(!root.join("Set/melodico.json").exists());
    assert!(!root.join("Solo/melodico.json").exists());
    assert!(!root.join("Set/CD1/01.txt").exists());
    assert_eq!(control("resume").await.0, 409);
    app.stop().await;
}

#[tokio::test]
async fn retry_only_failed_items_and_preserve_a_personal_file_that_appears_later() {
    let app = TestApp::start().await;
    music(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir();
    fs::rename(root.join("Set"), root.join("Away")).unwrap();
    assert_eq!(start(&app, &admin, all()).await, 200);
    let status = wait(&app, &admin).await;
    assert_eq!(status["failed"], 3, "{status}");
    assert_eq!(status["written"], 2);
    fs::rename(root.join("Away"), root.join("Set")).unwrap();
    let personal = root.join("Set/CD1/01.txt");
    fs::write(&personal, "Personal text").unwrap();
    let portrait = root.join("Set/artist.jpg");
    fs::write(&portrait, "Personal portrait").unwrap();
    let check = || {
        send_json(
            &app,
            &admin,
            Method::POST,
            "/api/admin/library/access/music",
            Some(json!({"action":"recheck"})),
        )
    };
    let (status, report) = check().await;
    assert_eq!(status, 200, "{report}");
    assert_eq!(report["retried"]["done"], 1, "{report}");
    assert_eq!(report["saves"]["pending"], 0);
    assert_eq!(report["saves"]["conflicts"], 2);
    assert!(root.join("Set/melodico.json").exists());
    assert_eq!(check().await.1["saves"], report["saves"]);
    assert_eq!(fs::read_to_string(&personal).unwrap(), "Personal text");
    assert_eq!(fs::read_to_string(&portrait).unwrap(), "Personal portrait");
    fs::remove_file(&portrait).unwrap();
    assert_eq!(check().await.1["saves"]["conflicts"], 2);
    assert!(!portrait.exists());
    fs::copy(app.data_dir().join("deezer/artists/99.jpg"), &portrait).unwrap();
    let stamp = fs::metadata(&portrait).unwrap().modified().unwrap();
    assert_eq!(check().await.1["saves"]["conflicts"], 1);
    assert_eq!(fs::metadata(&portrait).unwrap().modified().unwrap(), stamp);
    melodico_scanner::scan(&app.db, &app.events, &root)
        .await
        .unwrap();
    let text=sqlx::query_scalar::<_,String>(
        "SELECT json_extract(l.body,'$[0].value') FROM track_lyrics l JOIN tracks t ON l.track_id=t.id WHERE t.path='Set/CD1/01.flac'")
        .fetch_one(app.db.read()).await.unwrap();
    assert_eq!(text, "Example");
    assert_eq!(fs::read_to_string(&personal).unwrap(), "Personal text");
    fs::write(&personal, "Example\n").unwrap();
    assert_eq!(check().await.1["saves"]["conflicts"], 0);
    app.stop().await;
}

#[tokio::test]
async fn transfer_copies_local_portraits_without_the_archive_and_keeps_their_date() {
    let app = TestApp::start().await;
    music(&app).await;
    let root = app.music_dir();
    let source = root.join("Solo/artist.jpg");
    let archive = app.data_dir().join("deezer/artists/99.jpg");
    fs::rename(&archive, &source).unwrap();
    let bytes = fs::read(&source).unwrap();
    let hash = melodico_scanner::covers::hash(&bytes);
    sqlx::query("UPDATE artists SET image_ref=NULL")
        .execute(app.db.write())
        .await
        .unwrap();
    let photo = json!({"path":"artist.jpg","updatedAt":"2021-02-02T00:00:00Z","sha256":hash});
    let doc = json!({"type":"album","format":"melodico","schemaVersion":2,"album":{},"artist":{"photo":photo}});
    fs::write(root.join("Solo/melodico.json"), doc.to_string()).unwrap();
    melodico_scanner::scan(&app.db, &app.events, &root)
        .await
        .unwrap();
    let (_, admin) = app.user("ada", "admin").await;
    assert_eq!(start(&app, &admin, all()).await, 200);
    let status = wait(&app, &admin).await;
    assert_eq!(status["state"], "done", "{status}");
    assert_eq!(fs::read(root.join("Set/artist.jpg")).unwrap(), bytes);
    let target =
        melodico_core::collection::read_album(&fs::read(root.join("Set/melodico.json")).unwrap())
            .unwrap();
    assert_eq!(target["artist"]["photo"], photo);
    let managed = sqlx::query_scalar::<_, String>(
        "SELECT managed FROM artist_copies WHERE managed IS NOT NULL",
    )
    .fetch_all(app.db.read())
    .await
    .unwrap();
    assert_eq!(managed, [hash]);
    assert!(!archive.exists());
}

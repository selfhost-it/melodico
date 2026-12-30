#[path = "batch/worker.rs"]
mod worker;
use super::{AUDIO, Client, MockServer, TestApp, Value, configure, fs, json, setup};
use crate::common::http::send_json;
use reqwest::Method;

const BATCH: &str = "/api/admin/lyrics/batch";

async fn summary(app: &TestApp, admin: &Client) -> Value {
    let (status, body) = send_json(app, admin, Method::GET, BATCH, None).await;
    assert_eq!(status, 200, "{body}");
    body
}

async fn start(app: &TestApp, client: &Client, request: Value) -> (u16, Value) {
    send_json(app, client, Method::POST, BATCH, Some(request)).await
}

async fn setup_batch(server: &MockServer) -> (TestApp, Client) {
    let (app, _, _) = setup(server, None).await;
    let (_, admin) = app.user("admin", "admin").await;
    sqlx::query("UPDATE tracks SET missing_since=1 WHERE id<>1")
        .execute(app.db.write())
        .await
        .unwrap();
    index_audio(&app, 1, AUDIO).await;
    (app, admin)
}

async fn index_audio(app: &TestApp, id: i64, path: &str) {
    use std::os::unix::fs::MetadataExt;
    let file = fs::metadata(app.music_dir().join(path)).unwrap();
    sqlx::query("UPDATE tracks SET file_size=?,file_mtime=? WHERE id=?")
        .bind(i64::try_from(file.len()).unwrap())
        .bind(file.mtime())
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
}

async fn add(app: &TestApp, id: i64) {
    let path = format!("Synthetic/Collection/{id}.flac");
    fs::write(app.music_dir().join(&path), b"synthetic").unwrap();
    sqlx::query(
        "INSERT INTO tracks (id,album_id,folder_id,path,file_size,file_mtime,fingerprint,
        title,sort_title,codec,container,is_lossless,is_hires,file_tags)
        VALUES(?,1,2,?,1,0,?,'override','override','flac','flac',1,0,?)",
    )
    .bind(id)
    .bind(&path)
    .bind(format!("fp{id}"))
    .bind(json!({"title":format!("Song {id}"),"artists":["Original"]}).to_string())
    .execute(app.db.write())
    .await
    .unwrap();
    index_audio(app, id, &path).await;
}

#[tokio::test]
async fn the_summary_counts_every_local_source_offline_with_lookup_disabled_too() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    for id in 5..=11 {
        add(&app, id).await;
    }
    let dir = app.music_dir().join("Synthetic/Collection");
    fs::write(dir.join("5.lrc"), "[00:01]timed").unwrap();
    sqlx::raw_sql(
        r#"
        INSERT INTO track_lyrics(track_id,fingerprint,body,retry_at) VALUES
        (6,'fp6','[{"start":null,"value":"saved"}]',NULL),
        (7,'fp7',NULL,NULL),
        (8,'fp8',NULL,unixepoch()+3600),
        (1,'fp1',NULL,0);
        UPDATE tracks SET file_tags='{"artists":["Original"]}' WHERE id=9;
    "#,
    )
    .execute(app.db.write())
    .await
    .unwrap();
    fs::remove_file(dir.join("10.flac")).unwrap();
    let embedded = std::process::Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=duration=1",
            "-metadata",
            "lyrics=embedded",
        ])
        .arg(dir.join("11.flac"))
        .status()
        .unwrap();
    assert!(embedded.success());
    let first = summary(&app, &admin).await;
    assert_eq!(
        first["counts"],
        json!({
            "total":8,"synced":1,"plain":2,"instrumental":1,"missing":4,
            "todo":1,"recent":1,"untagged":1,"unavailable":1
        })
    );
    assert_eq!(first, summary(&app, &admin).await);
    configure(&app, "off", "data").await;
    let off = summary(&app, &admin).await;
    assert_eq!(off["counts"], first["counts"]);
    assert_eq!(off["enabled"], false);
    assert_eq!(
        start(
            &app,
            &admin,
            json!({"confirm":true,"revision":first["revision"]})
        )
        .await
        .0,
        403
    );
    assert!(server.received_requests().await.unwrap().is_empty());
    app.stop().await;
}

#[tokio::test]
async fn confirmation_needs_an_enabled_music_admin_and_the_current_destination() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    let plan = summary(&app, &admin).await;
    let request = json!({"confirm":true,"revision":plan["revision"]});
    let (_, other) = app.user("ordinary", "user").await;
    let (id, limited) = app.user("limited", "admin").await;
    sqlx::query("UPDATE users SET lib_music=0 WHERE id=?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    for client in [&other, &limited] {
        assert_eq!(
            send_json(&app, client, Method::GET, BATCH, None).await.0,
            403
        );
        assert_eq!(start(&app, client, request.clone()).await.0, 403);
    }
    for body in [
        json!({"revision":plan["revision"]}),
        json!({"confirm":false,"revision":plan["revision"]}),
    ] {
        assert_eq!(start(&app, &admin, body).await.0, 422);
    }
    configure(&app, "automatic", "album").await;
    assert_eq!(start(&app, &admin, request).await.0, 409);
    fs::write(app.music_dir().join(AUDIO).with_extension("txt"), "manual").unwrap();
    let none = summary(&app, &admin).await;
    assert_eq!(none["counts"]["todo"], 0);
    assert_eq!(
        start(
            &app,
            &admin,
            json!({"confirm":true,"revision":none["revision"]})
        )
        .await
        .0,
        409
    );
    assert!(server.received_requests().await.unwrap().is_empty());
    assert!(
        melodico_core::jobs::current(&app.db, "lyrics_batch")
            .await
            .unwrap()
            .is_none()
    );
    app.stop().await;
}

#[tokio::test]
async fn opening_library_health_only_reads_the_index() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    for id in 5..=9 {
        add(&app, id).await;
    }
    sqlx::raw_sql(
        r#"
        INSERT INTO track_lyrics(track_id,fingerprint,body,retry_at) VALUES
        (6,'fp6','[{"start":null,"value":"saved"}]',NULL),
        (7,'fp7',NULL,NULL),
        (8,'fp8',NULL,unixepoch()+3600);
        UPDATE tracks SET file_tags='{"embedded_lyrics":"synced"}' WHERE id=5;
        UPDATE tracks SET file_tags='{}' WHERE id=9;
    "#,
    )
    .execute(app.db.write())
    .await
    .unwrap();
    fs::remove_dir_all(app.music_dir()).unwrap();
    let (status, result) =
        send_json(&app, &admin, Method::GET, &format!("{BATCH}/counts"), None).await;
    assert_eq!(status, 200);
    assert_eq!(
        result,
        json!({
            "total":6,"synced":1,"plain":1,"instrumental":1,"missing":3,
            "todo":1,"recent":1,"untagged":1,"unavailable":0
        })
    );
    assert!(server.received_requests().await.unwrap().is_empty());
    app.stop().await;
}

#[tokio::test]
#[ignore = "large synthetic library timing"]
async fn indexed_counts_for_a_hundred_thousand_tracks() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    sqlx::query(
        "WITH RECURSIVE seq(i) AS (VALUES(5) UNION ALL SELECT i+1 FROM seq WHERE i<100003)
        INSERT INTO tracks (id,album_id,folder_id,path,file_size,file_mtime,fingerprint,
        title,sort_title,codec,container,is_lossless,is_hires,file_tags)
        SELECT i,1,2,i||'.flac',1,0,'fp'||i,'song','song','flac','flac',1,0,
               json_object('title','track '||i,'artists',json_array('Artist')) FROM seq",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let now = std::time::Instant::now();
    let (_, result) = send_json(&app, &admin, Method::GET, &format!("{BATCH}/counts"), None).await;
    eprintln!("100k indexed lyrics counts: {:?}", now.elapsed());
    assert_eq!(result["todo"], 100_000);
    assert!(server.received_requests().await.unwrap().is_empty());
    app.stop().await;
}

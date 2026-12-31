#[path = "audio.rs"]
mod audio;
#[path = "restart.rs"]
mod restart;
use super::super::{expect_one, request};
use super::{
    AUDIO, BATCH, Client, Method, MockServer, TestApp, Value, add, configure, fs, json, send_json,
    setup_batch, start, summary,
};
use std::time::{Duration, Instant};
use wiremock::{
    Mock, Request, ResponseTemplate,
    matchers::{method, query_param},
};

const STATUS: &str = "/api/admin/lyrics/batch/status";

async fn wait(app: &TestApp, admin: &Client, check: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let (code, status) = send_json(app, admin, Method::GET, STATUS, None).await;
            assert_eq!(code, 200, "{status}");
            if check(&status["job"]) {
                return status["job"].clone();
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("job status")
}

async fn begin(app: &TestApp, admin: &Client) -> i64 {
    let plan = summary(app, admin).await;
    let (code, result) = start(
        app,
        admin,
        json!({"confirm":true,"revision":plan["revision"]}),
    )
    .await;
    assert_eq!(code, 202, "{result}");
    result["job_id"].as_i64().unwrap()
}

async fn resume(app: &TestApp, admin: &Client, job: i64) -> i64 {
    let (code, result) = start(app, admin, json!({"confirm":true,"resume":job})).await;
    assert_eq!(code, 202, "{result}");
    result["job_id"].as_i64().unwrap()
}

async fn end(app: &TestApp, admin: &Client, id: i64, state: &str) -> Value {
    let result = wait(app, admin, |job| {
        job["id"] == id && job["state"] != "running"
    })
    .await;
    assert_eq!(result["state"], state, "{result}");
    result
}

fn text() -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_json(json!({"instrumental":false,"plainLyrics":"Synthetic line"}))
}

#[tokio::test]
async fn outcomes_and_progress_are_aggregate_only_and_the_provider_sees_only_original_tags() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    configure(&app, "on_demand", "album").await;
    for id in 5..=7 {
        add(&app, id).await;
    }
    expect_one(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false,"syncedLyrics":"[00:02.30]timed","plainLyrics":"unused"
        })),
    )
    .await;
    for (name, response) in [
        ("Song 5", text()),
        ("Song 6", ResponseTemplate::new(404)),
        (
            "Song 7",
            ResponseTemplate::new(200).set_body_json(json!({"instrumental":true})),
        ),
    ] {
        Mock::given(query_param("track_name", name))
            .respond_with(response)
            .expect(1)
            .mount(&server)
            .await;
    }
    let mut events = app.events.subscribe();
    let start_time = Instant::now();
    let id = begin(&app, &admin).await;
    let job = end(&app, &admin, id, "done").await;
    assert!(start_time.elapsed() >= Duration::from_secs(3));
    let c = &job["counters"];
    assert_eq!(c["total"], 4);
    assert_eq!(c["done"], 4);
    for kind in ["synced", "plain", "instrumental", "missing"] {
        assert_eq!(c[kind], 1);
    }
    let path = app.music_dir().join(AUDIO);
    assert_eq!(
        fs::read_to_string(path.with_extension("lrc")).unwrap(),
        "[00:02.300]timed\n"
    );
    assert_eq!(
        fs::read_to_string(path.with_file_name("5.txt")).unwrap(),
        "Synthetic line\n"
    );
    let counts = summary(&app, &admin).await;
    assert_eq!(counts["counts"]["todo"], 0);
    assert_eq!(counts["counts"]["recent"], 1);
    let mut progress = 0;
    while let Ok(event) = events.try_recv() {
        for secret in [
            "Synthetic",
            "Original",
            "Collection",
            "Test",
            "fp1",
            ".flac",
            ".txt",
            "timed",
        ] {
            assert!(!event.data.contains(secret), "{}", event.data);
        }
        if event.name == "job.progress" {
            progress += 1;
        }
    }
    assert!(progress > 0);
    app.stop().await;
}

#[tokio::test]
async fn stop_during_retry_after_then_resume_even_after_restart_and_skip_completed_lookups() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    add(&app, 5).await;
    expect_one(&server, ResponseTemplate::new(404)).await;
    Mock::given(query_param("track_name", "Song 5"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "2"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(query_param("track_name", "Song 5"))
        .respond_with(text())
        .expect(1)
        .mount(&server)
        .await;
    let started = Instant::now();
    let id = begin(&app, &admin).await;
    let delayed = wait(&app, &admin, |j| {
        j["counters"]["retry_at"].as_i64().unwrap_or(0) > 0
    })
    .await;
    assert_eq!(delayed["counters"]["done"], 1);
    assert_eq!(
        crate::common::http::send(&app, &admin, Method::DELETE, BATCH, None)
            .await
            .status(),
        202
    );
    end(&app, &admin, id, "cancelled").await;
    // Simulate process startup after the stop left a running job in SQLite.
    sqlx::query("UPDATE jobs SET state='running' WHERE id=?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let _jobs = melodico_core::jobs::Jobs::new(
        app.db.clone(),
        app.events.clone(),
        [app.state.lyrics.job()],
    )
    .await
    .unwrap();
    end(&app, &admin, id, "failed").await;
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
    assert_eq!(
        start(&app, &admin, json!({"confirm":true,"resume":id+1}))
            .await
            .0,
        409
    );
    let resumed = resume(&app, &admin, id).await;
    let job = end(&app, &admin, resumed, "done").await;
    assert!(started.elapsed() >= Duration::from_secs(3));
    assert_eq!(job["counters"]["missing"], 1);
    assert_eq!(job["counters"]["plain"], 1);
    let text = melodico_core::metrics::metrics().render(&app.db);
    assert!(text.contains(r#"enrichment_items_total{kind="lyrics",result="empty"}"#));
    assert!(text.contains(r#"enrichment_items_total{kind="lyrics",result="ok"}"#));
    assert!(text.contains(r#"provider_throttle_seconds_count{service="lrclib"}"#));
    assert!(!app.music_dir().join(AUDIO).with_file_name("5.txt").exists());
    app.stop().await;
}

#[tokio::test]
async fn disabling_while_rate_limited_pauses_the_job_and_requires_explicit_resume() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    expect_one(
        &server,
        ResponseTemplate::new(429).insert_header("Retry-After", "90"),
    )
    .await;
    let id = begin(&app, &admin).await;
    wait(&app, &admin, |j| {
        j["counters"]["retry_at"].as_i64().unwrap_or(0) > 0
    })
    .await;
    configure(&app, "off", "data").await;
    let job = end(&app, &admin, id, "failed").await;
    assert_eq!(job["error"], "LRCLIB disabled");
    assert_eq!(job["counters"]["done"], 0);
    assert_eq!(
        start(&app, &admin, json!({"confirm":true,"resume":id}))
            .await
            .0,
        403
    );
    configure(&app, "automatic", "data").await;
    assert_eq!(
        send_json(&app, &admin, Method::GET, STATUS, None).await.1["job"]["id"],
        id
    );
    app.stop().await;
}

#[tokio::test]
async fn transient_errors_leave_the_same_track_resumable_and_a_listener_cannot_duplicate_it() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(502))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    expect_one(&server, text().set_delay(Duration::from_millis(150))).await;
    let id = begin(&app, &admin).await;
    let job = end(&app, &admin, id, "failed").await;
    assert_eq!(job["error"], "LRCLIB unavailable");
    assert_eq!(job["counters"]["missing"], 0);
    assert_eq!(job["counters"]["done"], 0);
    let resume_id = resume(&app, &admin, id).await;
    tokio::time::timeout(Duration::from_secs(15), async {
        while server.received_requests().await.unwrap().len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(request(&app, &admin, "play").await["status"], "found");
    let job = end(&app, &admin, resume_id, "done").await;
    assert_eq!(job["counters"]["plain"], 1);
    assert!(!app.music_dir().join(AUDIO).with_extension("txt").exists());
    app.stop().await;
}

#[tokio::test]
async fn a_local_edit_during_lookup_and_replaced_candidates_are_never_overwritten() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    configure(&app, "automatic", "album").await;
    add(&app, 5).await;
    let plan = summary(&app, &admin).await;
    add(&app, 6).await;
    sqlx::query("UPDATE tracks SET fingerprint='replaced' WHERE id=5")
        .execute(app.db.write())
        .await
        .unwrap();
    let file = app.music_dir().join(AUDIO).with_extension("txt");
    let target = file.clone();
    Mock::given(query_param("track_name", "Test"))
        .respond_with(move |_: &Request| {
            fs::write(&target, "hand edit").unwrap();
            text()
        })
        .expect(1)
        .mount(&server)
        .await;
    let (code, result) = start(
        &app,
        &admin,
        json!({"confirm":true,"revision":plan["revision"]}),
    )
    .await;
    assert_eq!(code, 202);
    let job = end(&app, &admin, result["job_id"].as_i64().unwrap(), "done").await;
    assert_eq!(job["counters"]["kept"], 1);
    assert_eq!(job["counters"]["skipped"], 1);
    assert_eq!(fs::read_to_string(file).unwrap(), "hand edit");
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM track_lyrics")
            .fetch_one(app.db.read())
            .await
            .unwrap(),
        0
    );
    app.stop().await;
}

#[tokio::test]
async fn read_only_folder_keeps_a_pending_database_result_for_the_existing_retry() {
    use std::os::unix::fs::PermissionsExt;
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    configure(&app, "automatic", "album").await;
    let path = app.music_dir().join(AUDIO).with_extension("txt");
    let parent = path.parent().unwrap();
    let old = fs::metadata(parent).unwrap().permissions();
    fs::set_permissions(parent, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(&path, "").is_ok() {
        // A privileged test process can still write. Block the target name.
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
    }
    expect_one(&server, text()).await;
    let id = begin(&app, &admin).await;
    let job = end(&app, &admin, id, "done").await;
    assert_eq!(job["counters"]["pending"], 1);
    assert!(!path.is_file());
    assert_eq!(request(&app, &admin, "read").await["status"], "found");
    fs::set_permissions(parent, old).unwrap();
    if !path.is_dir() {
        melodico_scanner::lyrics::retry(&app.db, &app.music_dir())
            .await
            .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap().trim(), "Synthetic line");
        let current = send_json(&app, &admin, Method::GET, STATUS, None).await.1;
        assert_eq!(current["job"]["counters"]["pending"], 0);
    }
    app.stop().await;
}

#[tokio::test]
async fn empty_provider_records_do_not_cache_misses_or_block_other_tracks() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    for id in 5..=7 {
        add(&app, id).await;
    }
    for (name, body) in [
        (
            "Test",
            json!({"instrumental":false,"plainLyrics":null,"syncedLyrics":null}),
        ),
        (
            "Song 5",
            json!({"instrumental":false,"plainLyrics":"","syncedLyrics":" "}),
        ),
        (
            "Song 6",
            json!({"instrumental":false,"syncedLyrics":"[00:02]"}),
        ),
        (
            "Song 7",
            json!({"instrumental":false,"plainLyrics":"Synthetic line"}),
        ),
    ] {
        Mock::given(query_param("track_name", name))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .expect(1)
            .mount(&server)
            .await;
    }
    let id = begin(&app, &admin).await;
    let job = end(&app, &admin, id, "done").await;
    let c = &job["counters"];
    assert_eq!(c["done"], 4);
    assert_eq!(c["unusable"], 3);
    assert_eq!(c["plain"], 1);
    assert_eq!(c["missing"], 0);
    let next = summary(&app, &admin).await;
    assert_eq!(next["counts"]["todo"], 3);
    assert_eq!(next["counts"]["recent"], 0);
    app.stop().await;
}

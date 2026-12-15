//! The Deezer client against a fake server (wiremock): rate limit, quota, errors, timeout and the
//! setting "Deezer on".

use std::time::{Duration, Instant};

use melodico_core::db::Db;
use melodico_core::db::testing::temp_db;
use melodico_providers::deezer::{Deezer, ENABLED_KEY, Error};
use serde_json::{Value, json};
use url::Url;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A client of `server` and its database; keep the first value as long as the client.
async fn client(server: &MockServer) -> (impl Sized, Db, Deezer) {
    let (dir, db) = temp_db().await;
    let base = Url::parse(&server.uri()).unwrap();
    let deezer = Deezer::new(db.clone(), base).unwrap();
    (dir, db, deezer)
}

fn ok(body: &Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

/// A Deezer error: HTTP 200 with the error in the body.
fn deezer_error(code: i64, message: &str) -> ResponseTemplate {
    ok(&json!({"error": {"type": "Exception", "message": message, "code": code}}))
}

async fn set(db: &Db, key: &str, value: &str) {
    sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)")
        .bind(key)
        .bind(value)
        .execute(db.write())
        .await
        .unwrap();
}

#[tokio::test]
async fn sends_the_user_agent_and_the_query_and_reads_the_json() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/search/album"))
        .and(query_param("q", "AC/DC & friends"))
        .and(header(
            "user-agent",
            concat!("melodico/", env!("CARGO_PKG_VERSION")),
        ))
        .respond_with(ok(&json!({"data": [], "total": 0})))
        .expect(1)
        .mount(&server)
        .await;
    let (_dir, _db, deezer) = client(&server).await;
    let body: Value = deezer
        .get("search/album", &[("q", "AC/DC & friends")])
        .await
        .unwrap();
    assert_eq!(body, json!({"data": [], "total": 0}));
}

#[tokio::test]
async fn the_quota_error_is_tried_again_with_a_growing_wait() {
    let server = MockServer::start().await;
    Mock::given(path("/album/1"))
        .respond_with(deezer_error(4, "Quota limit exceeded"))
        .up_to_n_times(2)
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(path("/album/1"))
        .respond_with(ok(&json!({"id": 1})))
        .expect(1)
        .mount(&server)
        .await;
    let (_dir, _db, deezer) = client(&server).await;
    let start = Instant::now();
    let body: Value = deezer.get("album/1", &[]).await.unwrap();
    assert_eq!(body, json!({"id": 1}));
    // 2 s before the second attempt, 4 s before the third.
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_secs(6), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(8), "{elapsed:?}");
}

#[tokio::test]
async fn the_quota_error_gives_up_after_three_attempts() {
    let server = MockServer::start().await;
    Mock::given(path("/album/1"))
        .respond_with(deezer_error(4, "Quota limit exceeded"))
        .expect(3)
        .mount(&server)
        .await;
    let (_dir, _db, deezer) = client(&server).await;
    let result = deezer.get::<Value>("album/1", &[]).await;
    assert!(matches!(result, Err(Error::Quota)), "{result:?}");
}

#[tokio::test]
async fn not_found_is_http_404_or_code_800() {
    let server = MockServer::start().await;
    Mock::given(path("/album/404"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    Mock::given(path("/album/800"))
        .respond_with(deezer_error(800, "no data"))
        .expect(1)
        .mount(&server)
        .await;
    let (_dir, _db, deezer) = client(&server).await;
    for id in ["album/404", "album/800"] {
        let result = deezer.get::<Value>(id, &[]).await;
        assert!(matches!(result, Err(Error::NotFound)), "{id}: {result:?}");
    }
}

#[tokio::test]
async fn other_errors_keep_their_code() {
    let server = MockServer::start().await;
    Mock::given(path("/album/1"))
        .respond_with(deezer_error(600, "Invalid query"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/album/2"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&server)
        .await;
    Mock::given(path("/album/3"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>"))
        .mount(&server)
        .await;
    let (_dir, _db, deezer) = client(&server).await;
    let api = deezer.get::<Value>("album/1", &[]).await;
    assert!(
        matches!(&api, Err(Error::Api { code: 600, message }) if message == "Invalid query"),
        "{api:?}"
    );
    let status = deezer.get::<Value>("album/2", &[]).await;
    assert!(matches!(status, Err(Error::Status(403))), "{status:?}");
    let invalid = deezer.get::<Value>("album/3", &[]).await;
    assert!(matches!(invalid, Err(Error::Invalid(_))), "{invalid:?}");
}

#[tokio::test]
async fn a_slow_answer_times_out_after_15_seconds() {
    let server = MockServer::start().await;
    Mock::given(path("/album/1"))
        .respond_with(ok(&json!({"id": 1})).set_delay(Duration::from_secs(20)))
        .mount(&server)
        .await;
    let (_dir, _db, deezer) = client(&server).await;
    let start = Instant::now();
    let result = deezer.get::<Value>("album/1", &[]).await;
    assert!(matches!(result, Err(Error::Unreachable(_))), "{result:?}");
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_secs(15), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(17), "{elapsed:?}");
}

#[tokio::test]
async fn no_connection_or_a_server_error_is_unreachable() {
    let server = MockServer::start().await;
    Mock::given(path("/album/1"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let (_dir, _db, deezer) = client(&server).await;
    let busy = deezer.get::<Value>("album/1", &[]).await;
    assert!(matches!(busy, Err(Error::Unreachable(_))), "{busy:?}");
    // A port where nothing listens.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (_closed_dir, closed_db) = temp_db().await;
    let base = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
    let closed = Deezer::new(closed_db, base).unwrap();
    let refused = closed.get::<Value>("album/1", &[]).await;
    assert!(matches!(refused, Err(Error::Unreachable(_))), "{refused:?}");
}

#[tokio::test]
async fn never_more_than_40_requests_in_5_seconds() {
    let server = MockServer::start().await;
    Mock::given(path("/album/1"))
        .respond_with(ok(&json!({"id": 1})))
        .expect(41)
        .mount(&server)
        .await;
    let (_dir, _db, deezer) = client(&server).await;
    let start = Instant::now();
    for _ in 0..40 {
        deezer.get::<Value>("album/1", &[]).await.unwrap();
    }
    assert!(
        start.elapsed() < Duration::from_secs(4),
        "40 requests go at once"
    );
    // The 41st waits until the first is 5 seconds old.
    deezer.get::<Value>("album/1", &[]).await.unwrap();
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_secs(5), "{elapsed:?}");
}

#[tokio::test]
async fn deezer_off_sends_nothing() {
    let server = MockServer::start().await;
    Mock::given(path("/album/1"))
        .respond_with(ok(&json!({"id": 1})))
        .expect(2)
        .mount(&server)
        .await;
    let (_dir, db, deezer) = client(&server).await;
    // No value: on, the default.
    deezer.get::<Value>("album/1", &[]).await.unwrap();
    set(&db, ENABLED_KEY, "false").await;
    let off = deezer.get::<Value>("album/1", &[]).await;
    assert!(matches!(off, Err(Error::Disabled)), "{off:?}");
    set(&db, ENABLED_KEY, "true").await;
    deezer.get::<Value>("album/1", &[]).await.unwrap();
    // An invalid value counts as off.
    set(&db, ENABLED_KEY, r#""maybe""#).await;
    let invalid = deezer.get::<Value>("album/1", &[]).await;
    assert!(matches!(invalid, Err(Error::Disabled)), "{invalid:?}");
}

#[tokio::test]
async fn an_unreadable_setting_sends_nothing() {
    let server = MockServer::start().await;
    Mock::given(path("/album/1"))
        .respond_with(ok(&json!({"id": 1})))
        .expect(0)
        .mount(&server)
        .await;
    let (_dir, db, deezer) = client(&server).await;
    // The read fails: Deezer counts as off, whatever the admin chose.
    sqlx::query("DROP TABLE settings")
        .execute(db.write())
        .await
        .unwrap();
    let off = deezer.get::<Value>("album/1", &[]).await;
    assert!(matches!(off, Err(Error::Disabled)), "{off:?}");
}

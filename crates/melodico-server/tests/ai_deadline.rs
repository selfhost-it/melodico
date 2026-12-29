//! An invalid completion permits one retry. Its own provider timeout can outlive
//! the remaining time on the request, so interrupt it at the real API deadline.
mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::{Json, Router, routing::post};
use common::TestApp;
use common::http::send_json;
use melodico_core::ai::{self, Function, Provider, usage};
use melodico_providers::ai::Auth;
use melodico_server::ai::{Ai, Endpoint};
use reqwest::Method;
use serde_json::{Value, json};
use tokio::time::{advance, pause, resume, timeout};

async fn answer(counter: Arc<AtomicUsize>) -> Json<Value> {
    let index = counter.fetch_add(1, Ordering::SeqCst);
    // Each attempt stays below 25 s but the pair exceeds the 30 s route timeout.
    // Advance the clock only inside the fake provider, after the network round trip starts.
    if matches!(index, 1 | 2) {
        pause();
        advance(Duration::from_secs(16)).await;
        resume();
    }
    let content = if index == 1 {
        "invalid"
    } else {
        r#"{"prompt":"sample"}"#
    };
    Json(json!({"choices":[{"message":{"content":content}}]}))
}

/// Include every day so that passing midnight cannot hide a leaked reservation.
async fn counts(app: &TestApp, user: i64) -> (i64, i64) {
    sqlx::query_as(
        "SELECT COALESCE(SUM(count) FILTER (WHERE user_id=? AND function='cover_prompt'), 0),
                COALESCE(SUM(count), 0) FROM ai_usage WHERE function <> 'cover_image'",
    )
    .bind(user)
    .fetch_one(app.db.read())
    .await
    .unwrap()
}

#[tokio::test]
async fn a_cancelled_retry_refunds_both_limits_once_and_the_next_suggestion_succeeds() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let router = Router::new().route("/chat/completions", post(move || answer(counter.clone())));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = Endpoint {
        url: Some(format!("http://{}", listener.local_addr().unwrap())),
        auth: Auth::Bearer("test".into()),
    };
    let provider = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let app = TestApp::start_ai(Ai::new([(Provider::Google, endpoint)])).await;
    let (id, admin) = app.user("admin", "admin").await;
    ai::accept(&app.db, Provider::Google, id, 1).await.unwrap();
    ai::assign(
        &app.db,
        Function::CoverPrompt,
        Provider::Google,
        "test-model",
    )
    .await
    .unwrap();
    let limits = usage::Limits {
        user_text: 2,
        server_text: 2,
        ..usage::Limits::default()
    };
    let value = serde_json::to_string(&limits).unwrap();
    melodico_core::settings::save(&app.db, &[(usage::LIMITS_KEY, value)])
        .await
        .unwrap();
    let (_, playlist) = send_json(
        &app,
        &admin,
        Method::POST,
        "/api/playlists",
        Some(json!({"name":"Sample"})),
    )
    .await;
    let path = format!("/api/playlists/{}/cover/prompt", playlist["id"]);
    let suggest = || send_json(&app, &admin, Method::POST, &path, None);

    assert_eq!(suggest().await.0, 200);
    assert_eq!(counts(&app, id).await, (1, 1));
    let (status, error) = suggest().await;
    assert_eq!(status, 504);
    assert_eq!(error["error"]["code"], "timeout");
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    timeout(Duration::from_secs(5), async {
        while counts(&app, id).await == (2, 2) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the interrupted call returns its reservation");
    assert_eq!(counts(&app, id).await, (1, 1));

    let (status, reply) = suggest().await;
    assert_eq!(status, 200);
    assert_eq!(reply["refined"], true);
    assert_eq!(counts(&app, id).await, (2, 2));
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    provider.abort();
    app.stop().await;
}

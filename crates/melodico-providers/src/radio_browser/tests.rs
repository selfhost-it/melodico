use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::routing::get;
use tokio::net::TcpListener;
use url::Url;

use super::{RadioBrowser, USER_AGENT};

/// A fake server that answers every request with `status` and the request's User-Agent and
/// query, and counts the requests.
async fn fake(status: StatusCode) -> (Url, Arc<AtomicUsize>) {
    fake_with(move |request| (status, request)).await
}

/// A fake server that answers every request with `answer` of the request's User-Agent and query,
/// and counts the requests.
async fn fake_with(
    answer: impl Fn(String) -> (StatusCode, String) + Clone + Send + Sync + 'static,
) -> (Url, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    let app = Router::new().route(
        "/json/stations",
        get(move |headers: HeaderMap, uri: Uri| {
            counter.fetch_add(1, Ordering::SeqCst);
            let agent = headers["user-agent"].to_str().unwrap().to_owned();
            let answer = answer(format!("{agent} {}", uri.query().unwrap_or_default()));
            async move { answer }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, hits)
}

/// The URL of a port where nothing listens.
async fn closed() -> Url {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    drop(listener);
    url
}

/// A server that accepts connections and never answers.
async fn silent() -> Url {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    tokio::spawn(async move {
        let mut open = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            open.push(socket);
        }
    });
    url
}

async fn stations(client: &RadioBrowser) -> Result<String, String> {
    let body = client
        .get("json/stations", &[("hidebroken", "true"), ("limit", "2")])
        .await?;
    Ok(String::from_utf8(body).unwrap())
}

#[tokio::test]
async fn a_request_names_the_app_and_keeps_its_query() {
    let (server, _) = fake(StatusCode::OK).await;
    let client = RadioBrowser::new(vec![server]).unwrap();
    assert!(USER_AGENT.starts_with("melodico/"));
    assert_eq!(
        stations(&client).await.unwrap(),
        format!("{USER_AGENT} hidebroken=true&limit=2")
    );
}

#[tokio::test]
async fn a_server_that_does_not_answer_passes_the_request_to_the_next() {
    let (failing, failures) = fake(StatusCode::SERVICE_UNAVAILABLE).await;
    let (working, answers) = fake(StatusCode::OK).await;
    let servers = vec![closed().await, silent().await, failing, working];
    let client = RadioBrowser::build(servers, Duration::from_millis(300)).unwrap();
    let start = Instant::now();
    assert!(stations(&client).await.unwrap().ends_with("limit=2"));
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "the silent server timed out"
    );
    assert_eq!(failures.load(Ordering::SeqCst), 1);
    let (_dir, db) = melodico_core::db::testing::temp_db().await;
    let text = melodico_core::metrics::metrics().render(&db);
    assert!(text.contains(r#"provider_retries_total{service="radio_browser",reason="timeout"}"#));
    // The next request goes straight to the server that answered.
    stations(&client).await.unwrap();
    assert_eq!(failures.load(Ordering::SeqCst), 1);
    assert_eq!(answers.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn an_answer_over_the_limit_passes_the_request_to_the_next() {
    let (huge, refused) = fake_with(|_| (StatusCode::OK, " ".repeat(9 << 20))).await;
    let (working, answers) = fake(StatusCode::OK).await;
    let client = RadioBrowser::new(vec![huge, working]).unwrap();
    assert!(stations(&client).await.unwrap().ends_with("limit=2"));
    assert_eq!(refused.load(Ordering::SeqCst), 1);
    assert_eq!(answers.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_client_error_is_not_tried_on_other_servers() {
    let (refusing, _) = fake(StatusCode::BAD_REQUEST).await;
    let (working, answers) = fake(StatusCode::OK).await;
    let client = RadioBrowser::new(vec![refusing, working]).unwrap();
    let error = stations(&client).await.unwrap_err();
    assert!(error.contains("400"), "{error}");
    assert_eq!(answers.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn when_no_server_answers_the_request_fails() {
    let client = RadioBrowser::new(vec![closed().await, closed().await]).unwrap();
    let error = stations(&client).await.unwrap_err();
    assert!(
        error.starts_with("radio-browser: no server answered"),
        "{error}"
    );
    assert!(RadioBrowser::new(Vec::new()).is_err());
}

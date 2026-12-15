//! Shutdown lets requests in flight finish, up to the grace period.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::routing::get;
use tokio::net::TcpListener;
use tokio::sync::{Notify, oneshot};

/// A server with one route that answers after `delay`, the sender that stops it, and a signal that a
/// request reached the route.
async fn slow_server(
    delay: Duration,
    grace: Duration,
) -> (
    String,
    oneshot::Sender<()>,
    tokio::task::JoinHandle<std::io::Result<()>>,
    Arc<Notify>,
) {
    // For the reqwest clients of the tests.
    melodico_providers::install_crypto_provider();
    let arrived = Arc::new(Notify::new());
    let signal = arrived.clone();
    let app = Router::new().route(
        "/slow",
        get(move || async move {
            signal.notify_one();
            tokio::time::sleep(delay).await;
            "done"
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/slow", listener.local_addr().unwrap());
    let (stop, stopped) = oneshot::channel();
    let shutdown = async {
        stopped.await.ok();
    };
    let server = tokio::spawn(melodico_server::serve(listener, app, shutdown, grace));
    (url, stop, server, arrived)
}

#[test]
fn the_grace_period_leaves_room_to_exit_within_10_s() {
    assert!(melodico_server::GRACE <= Duration::from_secs(8));
}

#[tokio::test]
async fn a_request_in_flight_finishes_after_shutdown_starts() {
    let (url, stop, server, arrived) =
        slow_server(Duration::from_millis(500), Duration::from_secs(10)).await;
    let request = tokio::spawn(reqwest::get(url));
    // Not a fixed sleep: under load the client can take longer to send the request than the sleep,
    // and shutdown then closes a connection with no request in flight.
    arrived.notified().await;
    stop.send(()).unwrap();
    let response = request.await.unwrap().expect("the request completes");
    assert_eq!(response.status(), 200);
    assert_eq!(response.text().await.unwrap(), "done");
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn shutdown_ends_after_the_grace_period_even_if_a_request_runs() {
    let grace = Duration::from_millis(300);
    let (url, stop, server, arrived) = slow_server(Duration::from_secs(60), grace).await;
    let request = tokio::spawn(reqwest::get(url));
    arrived.notified().await;
    let start = Instant::now();
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    assert!(
        start.elapsed() < grace + Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
    request.abort();
}

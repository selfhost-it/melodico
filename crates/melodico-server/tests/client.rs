//! The client's IP address through a running server: the address of the connection, and
//! `X-Forwarded-For` only from a trusted proxy.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use melodico_server::Site;
use melodico_server::client::ClientIp;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

/// The client IP that a server behind `trusted_proxies` sees for a request from 127.0.0.1 with
/// `X-Forwarded-For: 203.0.113.7`.
async fn seen(trusted_proxies: &[&str]) -> String {
    let site = Site {
        trusted_proxies: trusted_proxies.iter().map(|n| n.parse().unwrap()).collect(),
        ..Site::default()
    };
    let api = Router::new().route(
        "/ip",
        get(|ClientIp(ip): ClientIp| async move { ip.to_string() }),
    );
    let app = melodico_server::router(
        api,
        Router::new(),
        Router::new(),
        Router::new(),
        Arc::new(site),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/ip", listener.local_addr().unwrap());
    let (stop, stopped) = oneshot::channel::<()>();
    let shutdown = async {
        stopped.await.ok();
    };
    let server = tokio::spawn(melodico_server::serve(
        listener,
        app,
        shutdown,
        Duration::from_secs(1),
    ));
    melodico_providers::install_crypto_provider();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let response = client
        .get(url)
        .header("x-forwarded-for", "203.0.113.7")
        .send()
        .await
        .unwrap();
    let ip = response.text().await.unwrap();
    stop.send(()).ok();
    server.await.unwrap().unwrap();
    ip
}

#[tokio::test]
async fn a_trusted_proxy_tells_the_client_ip() {
    assert_eq!(seen(&["127.0.0.1/32"]).await, "203.0.113.7");
}

#[tokio::test]
async fn another_peer_cannot_forge_it() {
    assert_eq!(seen(&[]).await, "127.0.0.1");
}

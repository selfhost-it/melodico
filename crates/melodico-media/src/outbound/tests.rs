use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::http::{StatusCode, header};
use axum::routing::get;
use tokio::net::TcpListener;
use url::Url;

use super::{Found, Lookup, Outbound, check, public};

#[test]
fn only_public_addresses_are_public() {
    for ip in [
        "8.8.8.8",
        "1.1.1.1",
        "2a00:1450:4001::200e",
        "100.128.0.1",
        "172.32.0.1",
        "198.17.255.255",
        "198.20.0.1",
        "192.0.1.1",
        "2001:4860::8888",
    ] {
        assert!(public(ip.parse().unwrap()), "{ip}");
    }
    for ip in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "100.127.255.254",
        "224.0.0.1",
        "0.0.0.0",
        "0.1.2.3",
        "255.255.255.255",
        "240.0.0.1",
        "192.0.2.1",
        "::1",
        "::",
        "fc00::1",
        "fd12:3456::1",
        "fe80::1",
        "ff02::1",
        "::ffff:127.0.0.1",
        "::ffff:8.8.8.8",
        "::127.0.0.1",
        "64:ff9b::a00:1",
        "2001:db8::1",
        "198.18.0.5",
        "198.19.255.254",
        "192.0.0.8",
        "fec0::1",
        "2002:c0a8:101::1",
        "2001:0:4136:e378::1",
    ] {
        assert!(!public(ip.parse::<IpAddr>().unwrap()), "{ip}");
    }
}

#[test]
fn urls_are_checked_before_a_request() {
    for url in [
        "http://radio.example/logo.png",
        "https://8.8.8.8/",
        "http://[2a00:1450::1]/",
    ] {
        assert_eq!(check(&Url::parse(url).unwrap()), Ok(()), "{url}");
    }
    for url in [
        "http://127.0.0.1/",
        "http://10.0.0.1:8000/stream",
        "http://[::1]/",
        "http://[::ffff:192.168.1.1]/",
        "http://[2002:c0a8:0101::1]/",
        "http://198.18.0.5/",
        "ftp://radio.example/",
        "file:///etc/passwd",
    ] {
        assert!(check(&Url::parse(url).unwrap()).is_err(), "{url}");
    }
}

/// A server on loopback: `/to?url=…` redirects to `url`, `/ok` answers and counts.
async fn server() -> (SocketAddr, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    let app = Router::new()
        .route(
            "/to",
            get(
                |axum::extract::RawQuery(query): axum::extract::RawQuery| async move {
                    let query = query.unwrap();
                    let (_, target) = url::form_urlencoded::parse(query.as_bytes())
                        .next()
                        .unwrap();
                    (StatusCode::FOUND, [(header::LOCATION, target.into_owned())])
                },
            ),
        )
        .route(
            "/ok",
            get(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                async { "ok" }
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (address, hits)
}

/// The public client, with `public.test` standing for a public name that leads to `address`.
fn public_client(address: SocketAddr) -> Outbound {
    Outbound::resolving("public.test", address)
}

async fn status(outbound: &Outbound, url: &str) -> Result<StatusCode, String> {
    let response = outbound
        .get(&Url::parse(url).unwrap())?
        .send()
        .await
        .map_err(|e| format!("{e:?}"))?;
    Ok(response.status())
}

#[tokio::test]
async fn redirects_to_addresses_that_are_not_public_are_refused() {
    let (address, hits) = server().await;
    let port = address.port();
    let outbound = public_client(address);
    let start = format!("http://public.test:{port}/to?url=");
    // A public name: followed.
    let fine = format!("{start}http%3A%2F%2Fpublic.test%3A{port}%2Fok");
    assert_eq!(status(&outbound, &fine).await, Ok(StatusCode::OK));
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    // Loopback as an address, and as a name the client resolves itself.
    for target in [
        format!("http://127.0.0.1:{port}/ok"),
        format!("http://localhost:{port}/ok"),
        format!("http://[::1]:{port}/ok"),
    ] {
        let error = status(&outbound, &format!("{start}{target}"))
            .await
            .unwrap_err();
        assert!(
            error.contains("not a public address") || error.contains("no public address"),
            "{target}: {error}"
        );
    }
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_name_that_resolves_to_loopback_is_refused_and_a_local_station_is_not() {
    let (address, hits) = server().await;
    let url = format!("http://localhost:{}/ok", address.port());
    let error = status(&Outbound::new(false).unwrap(), &url)
        .await
        .unwrap_err();
    assert!(error.contains("no public address"), "{error}");
    let direct = format!("http://127.0.0.1:{}/ok", address.port());
    let error = status(&Outbound::new(false).unwrap(), &direct)
        .await
        .unwrap_err();
    assert!(error.contains("not a public address"), "{error}");
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    // A station an admin created may use the local network.
    assert_eq!(
        status(&Outbound::new(true).unwrap(), &url).await,
        Ok(StatusCode::OK)
    );
}

#[tokio::test]
async fn at_most_five_redirects_are_followed() {
    let (address, _) = server().await;
    let outbound = public_client(address);
    let mut url = format!("http://public.test:{}/ok", address.port());
    for _ in 0..6 {
        let encoded: String = url::form_urlencoded::byte_serialize(url.as_bytes()).collect();
        url = format!("http://public.test:{}/to?url={encoded}", address.port());
    }
    let error = status(&outbound, &url).await.unwrap_err();
    assert!(error.contains("too many redirects"), "{error}");
}

/// A DNS that gives the next of `answers` at each lookup (the last one once they run out), and
/// counts the lookups.
fn dns(answers: &[&str], lookups: &Arc<AtomicUsize>) -> Lookup {
    let answers: Vec<IpAddr> = answers.iter().map(|a| a.parse().unwrap()).collect();
    let lookups = lookups.clone();
    Arc::new(move |_host: String| -> Found {
        let n = lookups.fetch_add(1, Ordering::SeqCst);
        let ip = answers[n.min(answers.len() - 1)];
        Box::pin(async move { Ok(vec![SocketAddr::new(ip, 0)]) })
    })
}

#[tokio::test]
async fn a_name_that_resolves_to_a_private_address_is_refused() {
    let (address, hits) = server().await;
    let url = format!("http://radio.test:{}/ok", address.port());
    for ip in [
        "10.1.2.3",
        "192.168.0.10",
        "169.254.169.254",
        "100.64.0.1",
        "fd00::1",
    ] {
        let lookups = Arc::new(AtomicUsize::new(0));
        let outbound = Outbound::with_dns(dns(&[ip], &lookups), public);
        let error = status(&outbound, &url).await.unwrap_err();
        assert!(error.contains("no public address"), "{ip}: {error}");
        assert_eq!(lookups.load(Ordering::SeqCst), 1, "{ip}");
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

/// Stands for the public Internet in the tests of rebinding: the server of the test only.
fn only_the_test_server(ip: IpAddr) -> bool {
    ip == IpAddr::from([127, 0, 0, 1])
}

#[tokio::test]
async fn a_dns_answer_that_changes_after_the_check_changes_nothing() {
    let (address, hits) = server().await;
    let url = format!("http://radio.test:{}/ok", address.port());
    // Rebinding: the first answer passes the check, the next would lead to the local network. The
    // client looks up once and connects to the address it checked.
    let lookups = Arc::new(AtomicUsize::new(0));
    let rebinding = dns(&["127.0.0.1", "10.0.0.1"], &lookups);
    let outbound = Outbound::with_dns(rebinding, only_the_test_server);
    assert_eq!(status(&outbound, &url).await, Ok(StatusCode::OK));
    assert_eq!(lookups.load(Ordering::SeqCst), 1);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    // The other way round: a first answer that fails the check ends the request, with no second
    // lookup that could pass it.
    let lookups = Arc::new(AtomicUsize::new(0));
    let rebinding = dns(&["10.0.0.1", "127.0.0.1"], &lookups);
    let outbound = Outbound::with_dns(rebinding, only_the_test_server);
    let error = status(&outbound, &url).await.unwrap_err();
    assert!(error.contains("no public address"), "{error}");
    assert_eq!(lookups.load(Ordering::SeqCst), 1);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_stalled_tcp_dial_carries_a_timeout_kind() {
    let error = super::dial(std::future::pending(), std::time::Duration::ZERO)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert_eq!(error.to_string(), "no connection in time");
}

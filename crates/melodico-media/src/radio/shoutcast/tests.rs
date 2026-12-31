use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use crate::outbound::{Found, Lookup, Outbound};
use crate::radio::{Error, Streams};
use melodico_core::metrics::radio::Decision;

/// A fake Shoutcast v1 server on loopback. It answers every request with `status` and a stream
/// of type MP3, with metadata every 16 bytes, then closes; the requests it gets go to the receiver.
async fn server(status: &'static str) -> (SocketAddr, mpsc::UnboundedReceiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (requests, received) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let requests = requests.clone();
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buffer = [0; 1024];
                while !request.ends_with(b"\r\n\r\n") {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => request.extend_from_slice(&buffer[..n]),
                    }
                }
                let _ = requests.send(String::from_utf8_lossy(&request).into_owned());
                let head = "icy-name:Test\r\ncontent-type:audio/mpeg\r\nicy-metaint:16\r\n\r\n";
                let mut answer = format!("{status}\r\n{head}").into_bytes();
                answer.extend([b'x'; 16]);
                answer.push(2);
                answer.extend(b"StreamTitle='One';\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
                answer.extend([b'y'; 16]);
                let _ = socket.write_all(&answer).await;
            });
        }
    });
    (address, received)
}

#[tokio::test]
async fn a_shoutcast_v1_station_plays() {
    let (address, mut requests) = server("ICY 200 OK").await;
    let streams = Streams::with(
        Outbound::resolving("public.test", address),
        Outbound::new(true).unwrap(),
    );
    let (titles, mut received) = mpsc::unbounded_channel();
    let url = format!("http://public.test:{}/;", address.port());
    let mut outcome = Decision::Other;
    let mut live = streams
        .open_observed(
            &url,
            false,
            20,
            move |title| titles.send(title).unwrap(),
            &mut outcome,
        )
        .await
        .unwrap();
    assert_eq!(outcome, Decision::Ok);
    assert_eq!(live.content_type(), "audio/mpeg");
    let mut audio = Vec::new();
    while let Some(chunk) = live.next().await {
        audio.extend_from_slice(&chunk.unwrap());
    }
    assert_eq!(audio, [[b'x'; 16], [b'y'; 16]].concat());
    assert_eq!(received.try_recv().unwrap(), "One");
    assert_fallback("ok").await;
    // The first request is reqwest's, which refuses the answer.
    requests.recv().await.unwrap();
    let request = requests.recv().await.unwrap();
    let host = format!("Host: public.test:{}\r\n", address.port());
    assert!(request.starts_with("GET /; HTTP/1.0\r\n"), "{request}");
    assert!(request.contains(&host) && request.contains("Icy-MetaData: 1\r\n"));
}

#[tokio::test]
async fn a_shoutcast_v1_station_that_refuses_is_not_played() {
    let (address, _) = server("ICY 401 Service Unavailable").await;
    let streams = Streams::with(
        Outbound::resolving("public.test", address),
        Outbound::new(true).unwrap(),
    );
    let url = format!("http://public.test:{}/;", address.port());
    let mut outcome = Decision::Other;
    let Err(Error::Failed(error)) = streams
        .open_observed(&url, false, 20, |_| {}, &mut outcome)
        .await
    else {
        panic!("played");
    };
    assert_eq!(outcome, Decision::Network);
    assert!(error.contains("ICY 401"), "{error}");
    assert_fallback("error").await;
}

#[tokio::test]
async fn the_second_connection_is_checked_too() {
    let (address, _) = server("ICY 200 OK").await;
    // DNS rebinding: the name leads to the "public" 127.0.0.1 first, to 127.0.0.2 then.
    let calls = Arc::new(AtomicUsize::new(0));
    let lookup: Lookup = Arc::new(move |_| -> Found {
        let ip = if calls.fetch_add(1, Ordering::SeqCst) == 0 {
            [127, 0, 0, 1]
        } else {
            [127, 0, 0, 2]
        };
        Box::pin(async move { Ok(vec![SocketAddr::from((ip, 0))]) })
    });
    let public = Outbound::with_dns(lookup, |ip| ip == IpAddr::from([127, 0, 0, 1]));
    let streams = Streams::with(public, Outbound::new(true).unwrap());
    let url = format!("http://radio.test:{}/;", address.port());
    let Err(Error::Failed(error)) = streams.open(&url, false, 20, |_| {}).await else {
        panic!("played");
    };
    assert!(error.contains("no public address"), "{error}");
}

async fn assert_fallback(result: &str) {
    let dir = tempfile::tempdir().unwrap();
    let db = melodico_core::db::Db::open(dir.path()).await.unwrap();
    let text = melodico_core::metrics::metrics().render(&db);
    assert!(text.contains(&format!(
        r#"radio_shoutcast_fallbacks_total{{result="{result}"}}"#
    )));
    db.close().await;
}

#[tokio::test]
async fn the_second_connection_preserves_typed_timeouts() {
    use std::io::{Error as IoError, ErrorKind};
    for (kind, expected) in [
        (ErrorKind::TimedOut, Decision::Timeout),
        (ErrorKind::ConnectionRefused, Decision::Network),
    ] {
        let (address, mut requests) = server("ICY 200 OK").await;
        let calls = AtomicUsize::new(0);
        let lookup: Lookup = Arc::new(move |_| -> Found {
            let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
            Box::pin(async move {
                if first {
                    Ok(vec![SocketAddr::new(address.ip(), 0)])
                } else {
                    Err(IoError::new(kind, "same failure text"))
                }
            })
        });
        let public = Outbound::with_dns(lookup, |ip| ip.is_loopback());
        let streams = Streams::with(public, Outbound::new(true).unwrap());
        let url = format!("http://radio.test:{}/;", address.port());
        let mut outcome = Decision::Other;
        let Err(Error::Failed(error)) = streams
            .open_observed(&url, false, 20, |_| {}, &mut outcome)
            .await
        else {
            panic!("played");
        };
        assert_eq!(error, "same failure text");
        assert_eq!(outcome, expected);
        assert!(requests.try_recv().is_ok());
        assert_eq!(streams.open_now(), 0);
    }
}

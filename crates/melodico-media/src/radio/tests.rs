use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::header::CONTENT_TYPE;
use axum::response::IntoResponse;
use axum::routing::get;
use bytes::Bytes;
use futures_util::stream;
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use super::{Error, Streams, first_stream};
use crate::outbound::Outbound;

/// Counts the streams the fake station has seen end.
struct Gone(Arc<AtomicUsize>);

impl Drop for Gone {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// The part `i` of the stream `/live`: 16 bytes of audio, then a block of metadata.
fn part(i: usize) -> Vec<u8> {
    let mut part = vec![b'a' + u8::try_from(i % 26).unwrap(); 16];
    let title: &[u8] = if i < 2 {
        b"StreamTitle='One';\0\0\0\0\0\0\0\0\0\0\0\0\0\0"
    } else {
        b"StreamTitle='Two';\0\0\0\0\0\0\0\0\0\0\0\0\0\0"
    };
    part.push(2);
    part.extend(title);
    part
}

/// A fake Icecast station on loopback: `/live` streams with metadata every 16 bytes, a part every
/// 20 ms, until the listener leaves; `/list.pls` leads to it, `/to-local.m3u` to loopback,
/// `/to-hls.m3u` to `/hls.m3u8`, `/to-list.m3u` to `/list.pls`; `/aac` plays; `/hls.m3u8`, `/page` and
/// `/mixed` are not played.
async fn station() -> (SocketAddr, Arc<AtomicUsize>) {
    let gone = Arc::new(AtomicUsize::new(0));
    let counter = gone.clone();
    let live = move || {
        let guard = Gone(counter.clone());
        async move {
            let parts = stream::unfold((0, guard), |(i, guard)| async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                Some((Ok::<_, Infallible>(Bytes::from(part(i))), (i + 1, guard)))
            });
            (
                [
                    (CONTENT_TYPE, "audio/mpeg"),
                    (axum::http::HeaderName::from_static("icy-metaint"), "16"),
                ],
                Body::from_stream(parts),
            )
                .into_response()
        }
    };
    let app = Router::new()
        .route("/live", get(live))
        .route(
            "/list.pls",
            get(|| async {
                (
                    [(CONTENT_TYPE, "audio/x-scpls")],
                    "[playlist]\nFile1=live\n",
                )
            }),
        )
        .route(
            "/to-local.m3u",
            get(|| async { "http://127.0.0.1:9/live\n" }),
        )
        .route("/to-hls.m3u", get(|| async { "hls.m3u8\n" }))
        .route("/to-list.m3u", get(|| async { "list.pls\n" }))
        .route(
            "/hls.m3u8",
            get(|| async {
                let body = "#EXTM3U\n#EXT-X-TARGETDURATION:6\nseg.ts\n";
                ([(CONTENT_TYPE, "application/vnd.apple.mpegurl")], body)
            }),
        )
        .route(
            "/page",
            get(|| async { ([(CONTENT_TYPE, "text/html")], "<script>") }),
        )
        .route(
            "/mixed",
            get(|| async { ([(CONTENT_TYPE, "audio/mpeg, text/html")], "<script>") }),
        )
        .route(
            "/aac",
            get(|| async { ([(CONTENT_TYPE, "Audio/AAC; codecs=mp4a")], "audio") }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (address, gone)
}

fn streams(address: SocketAddr) -> Streams {
    let local = Outbound::new(true).unwrap();
    Streams::with(Outbound::resolving("public.test", address), local)
}

#[tokio::test]
async fn a_playlist_leads_to_its_stream_and_the_metadata_is_taken_out() {
    let (address, _) = station().await;
    let streams = streams(address);
    let (titles, mut received) = mpsc::unbounded_channel();
    let url = format!("http://public.test:{}/list.pls", address.port());
    let mut live = streams
        .open(&url, false, 20, move |title| titles.send(title).unwrap())
        .await
        .unwrap();
    assert_eq!(live.content_type(), "audio/mpeg");
    let mut audio = Vec::new();
    while audio.len() < 48 {
        audio.extend_from_slice(&live.next().await.unwrap().unwrap());
    }
    let expected: Vec<u8> = (0..3).flat_map(|i| part(i)[..16].to_vec()).collect();
    assert_eq!(audio[..48], expected[..]);
    assert_eq!(received.recv().await.unwrap(), "One");
    assert_eq!(received.recv().await.unwrap(), "Two");
}

#[tokio::test]
async fn hls_and_pages_are_not_played() {
    let (address, _) = station().await;
    let streams = streams(address);
    for path in ["hls.m3u8", "to-hls.m3u"] {
        let hls = format!("http://public.test:{}/{path}", address.port());
        let refused = streams.open(&hls, false, 20, |_| {}).await;
        assert!(matches!(refused, Err(Error::Hls)), "{path}: HLS played");
    }
    for (path, reason) in [
        ("to-list.m3u", "a playlist in a playlist"),
        ("page", "not audio"),
        ("mixed", "not audio"),
        ("missing", "404"),
    ] {
        let url = format!("http://public.test:{}/{path}", address.port());
        let Err(Error::Failed(error)) = streams.open(&url, false, 20, |_| {}).await else {
            panic!("{path} played");
        };
        assert!(error.contains(reason), "{path}: {error}");
    }
    assert_eq!(streams.open_now(), 0);
}

#[tokio::test]
async fn the_listener_gets_the_type_checked_without_parameters() {
    let (address, _) = station().await;
    let url = format!("http://public.test:{}/aac", address.port());
    let streams = streams(address);
    let live = streams.open(&url, false, 20, |_| {}).await.unwrap();
    assert_eq!(live.content_type(), "audio/aac");
}

#[tokio::test]
async fn the_station_sees_the_listener_leave() {
    let (address, gone) = station().await;
    let streams = streams(address);
    let url = format!("http://public.test:{}/live", address.port());
    let mut live = streams.open(&url, false, 20, |_| {}).await.unwrap();
    live.next().await.unwrap().unwrap();
    assert_eq!(streams.open_now(), 1);
    drop(live);
    assert_eq!(streams.open_now(), 0);
    for _ in 0..100 {
        if gone.load(Ordering::SeqCst) == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the station still streams");
}

#[tokio::test]
async fn no_more_streams_than_the_limit() {
    let (address, _) = station().await;
    let streams = streams(address);
    let url = format!("http://public.test:{}/live", address.port());
    let first = streams.open(&url, false, 1, |_| {}).await.unwrap();
    assert!(matches!(
        streams.open(&url, false, 1, |_| {}).await,
        Err(Error::Busy)
    ));
    drop(first);
    streams.open(&url, false, 1, |_| {}).await.unwrap();
}

#[tokio::test]
async fn only_a_station_of_an_admin_may_use_the_local_network() {
    let (address, _) = station().await;
    let streams = streams(address);
    let port = address.port();
    for (url, reason) in [
        (
            format!("http://127.0.0.1:{port}/live"),
            "not a public address",
        ),
        (format!("http://localhost:{port}/live"), "no public address"),
    ] {
        let Err(Error::Failed(error)) = streams.open(&url, false, 20, |_| {}).await else {
            panic!("{url} played");
        };
        assert!(error.contains(reason), "{url}: {error}");
        let mut live = streams.open(&url, true, 20, |_| {}).await.unwrap();
        assert!(live.next().await.unwrap().is_ok(), "{url}");
    }
    // A playlist of a public station cannot lead to the local network.
    let error = streams
        .open(
            &format!("http://public.test:{port}/to-local.m3u"),
            false,
            20,
            |_| {},
        )
        .await;
    assert!(matches!(error, Err(Error::Failed(e)) if e.contains("not a public address")));
}

#[test]
fn an_uploaded_playlist_gives_its_first_absolute_stream() {
    let pls = "[playlist]\nFile1=relative/live\nFile2=http://a.example:8000/live\n";
    let first = first_stream(pls).unwrap();
    assert_eq!(first.as_str(), "http://a.example:8000/live");
    let hls = "#EXTM3U\n#EXT-X-TARGETDURATION:10\nhttp://a.example/1.ts\n";
    assert_eq!(first_stream(hls), Err(Error::Hls));
    assert!(matches!(
        first_stream("#EXTM3U\nlive.mp3\n"),
        Err(Error::Failed(_))
    ));
    let large = format!("http://a.example/\n{}", "#".repeat(64 << 10));
    assert!(matches!(first_stream(&large), Err(Error::Failed(_))));
}

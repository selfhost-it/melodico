//! One isolated process for exact upstream counts.
use melodico_core::{
    db::Db,
    metrics::{metrics, radio::Relay},
};
use melodico_media::radio::{Live, Streams};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_util::sync::CancellationToken;

async fn play(streams: &Streams, stop: CancellationToken) -> (Live, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/private-station", listener.local_addr().unwrap());
    let server = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut data = [0; 1024];
        let n = socket.read(&mut data).await.unwrap();
        assert!(n > 0);
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4\r\n\r\n")
            .await
            .unwrap();
        socket
    };
    let (result, socket) = tokio::join!(streams.open(&url, true, 2, |_| {}), server);
    let mut live = result.unwrap();
    live.observe(Relay::new(stop));
    (live, socket)
}

fn count(text: &str, name: &str) -> u64 {
    text.lines()
        .find(|line| line.starts_with(name))
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .parse()
        .unwrap()
}

#[tokio::test]
async fn upstream_bytes_include_metadata_and_only_active_reads_are_timed() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    melodico_providers::install_crypto_provider();
    let streams = Streams::new().unwrap();
    let stop = CancellationToken::new();
    let (mut live, mut socket) = play(&streams, stop.clone()).await;
    socket
        .write_all(b"abcd\x01StreamTitle='x';efgh")
        .await
        .unwrap();
    let mut audio = Vec::new();
    while audio.len() < 8 {
        audio.extend(live.next().await.unwrap().unwrap());
    }
    assert_eq!(audio, b"abcdefgh");
    let text = metrics().render(&db);
    assert_eq!(count(&text, "melodico_radio_upstream_bytes_total"), 25);
    assert_eq!(count(&text, "melodico_radio_slots_in_use"), 1);
    let reads = count(&text, "melodico_radio_upstream_read_seconds_count");
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(
        count(
            &metrics().render(&db),
            "melodico_radio_upstream_read_seconds_count"
        ),
        reads
    );
    socket.write_all(b"\x02private-title").await.unwrap();
    socket.shutdown().await.unwrap();
    assert!(live.next().await.is_none());
    drop(live);
    let (live, _socket) = play(&streams, stop.clone()).await;
    drop(live);
    let (live, _socket) = play(&streams, stop.clone()).await;
    stop.cancel();
    drop(live);

    let (mut live, _socket) = play(&streams, CancellationToken::new()).await;
    tokio::time::pause();
    assert!(live.next().await.unwrap().is_err());
    tokio::time::resume();
    drop(live);
    let text = metrics().render(&db);
    for reason in ["eof", "client_left", "shutdown", "idle"] {
        assert!(
            text.contains(&format!(
                r#"radio_disconnects_total{{reason="{reason}"}} 1"#
            )),
            "{text}"
        );
    }
    assert!(text.contains(r#"radio_icy_blocks_total{result="ok"} 1"#));
    assert!(text.contains(r#"radio_icy_blocks_total{result="malformed"} 1"#));
    assert!(!text.contains("private-"));
    assert_eq!(count(&text, "melodico_radio_slots_in_use"), 0);
}

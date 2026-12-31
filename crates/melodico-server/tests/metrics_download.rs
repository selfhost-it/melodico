//! Exercise the process-wide gauge in its own test binary.
mod common;

use std::time::Duration;

use common::TestApp;
use common::library::{load, write_files};
use melodico_core::metrics::metrics;

async fn expect_active(app: &TestApp, count: u8) {
    let expected = format!("melodico_streams_active {count}");
    tokio::time::timeout(Duration::from_secs(5), async {
        while !metrics().render(&app.db).lines().any(|l| l == expected) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("missing {expected}"));
}

#[tokio::test]
async fn the_active_stream_gauge_includes_both_downloads_until_the_receivers_leave() {
    let app = TestApp::start().await;
    load(&app.db).await;
    write_files(&app.music_dir());
    let (_, client) = app.user("first", "user").await;
    let url = app.url("/api/tracks/1/download");
    assert!(
        !app.get("/api/tracks/1/download")
            .await
            .status()
            .is_success()
    );
    assert_eq!(client.head(&url).send().await.unwrap().status(), 200);
    assert_eq!(
        client
            .get(app.url("/api/tracks/999/download"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert!(
        !metrics()
            .render(&app.db)
            .contains("melodico_downloads_active")
    );
    let part = client
        .get(&url)
        .header("Range", "bytes=0-1")
        .send()
        .await
        .unwrap();
    assert_eq!(part.status(), 206);
    assert_eq!(part.bytes().await.unwrap().len(), 2);
    let (_, key) = app.app_key(&client).await;
    let params = format!("v=1.16.1&c=test&apiKey={key}");
    let file = app
        .get(&format!("/rest/download.view?{params}&id=tr-1"))
        .await;
    assert_eq!(file.status(), 200);
    let bytes = file.bytes().await.unwrap().len();
    let zip = app
        .get(&format!("/rest/download.view?{params}&id=al-1"))
        .await;
    let zip = zip.bytes().await.unwrap();
    assert!(zip.starts_with(b"PK"));
    let text = metrics().render(&app.db);
    for (kind, len, count) in [("track_file", bytes + 2, 2), ("album_zip", zip.len(), 1)] {
        assert!(text.contains(&format!(
            r#"melodico_download_bytes_total{{kind="{kind}"}} {len}"#
        )));
        assert!(text.contains(&format!(
            r#"melodico_downloads_total{{kind="{kind}",result="complete"}} {count}"#
        )));
    }
    // More than the TCP buffers, without allocating a large fixture.
    let path = app
        .music_dir()
        .join("Miles Davis/Kind of Blue/01 So What.flac");
    std::fs::File::create(path)
        .unwrap()
        .set_len(64 << 20)
        .unwrap();
    let (_, client) = app.user("listener", "user").await;
    expect_active(&app, 0).await;
    let mut track = client
        .get(app.url("/api/tracks/1/download"))
        .send()
        .await
        .unwrap();
    assert_eq!(track.status(), 200);
    track.chunk().await.unwrap().expect("a first chunk");
    expect_active(&app, 1).await;
    let mut album = client
        .get(app.url("/api/albums/1/download"))
        .send()
        .await
        .unwrap();
    assert_eq!(album.status(), 200);
    album.chunk().await.unwrap().expect("a ZIP chunk");
    expect_active(&app, 2).await;
    drop(track);
    expect_active(&app, 1).await;
    drop(album);
    expect_active(&app, 0).await;
    let text = metrics().render(&app.db);
    for kind in ["track_file", "album_zip"] {
        assert!(text.contains(&format!(
            r#"melodico_downloads_total{{kind="{kind}",result="early_close"}} 1"#
        )));
        assert!(text.contains(&format!(r#"melodico_downloads_active{{kind="{kind}"}} 0"#)));
    }
    assert!(!text.contains("melodico_audio_streams_started_total"));
    app.stop().await;
}

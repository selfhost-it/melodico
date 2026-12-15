//! The stream of the original file of a track: ranges, validators and who may listen.

mod common;

use common::TestApp;
use common::library::{load, write_files};
use reqwest::header::{
    ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG, IF_NONE_MATCH, IF_RANGE,
    LAST_MODIFIED, RANGE,
};
use serde_json::Value;

/// The size of "So What": more than three chunks of 64 KiB.
const SIZE: usize = 200_000;

/// The library, with "So What" (track 1) of [`SIZE`] bytes, and the bytes of that file.
async fn library(app: &TestApp) -> Vec<u8> {
    load(&app.db).await;
    write_files(&app.music_dir());
    let bytes: Vec<u8> = (0..SIZE).map(|i| u8::try_from(i % 253).unwrap()).collect();
    let path = app
        .music_dir()
        .join("Miles Davis/Kind of Blue/01 So What.flac");
    std::fs::write(path, &bytes).unwrap();
    bytes
}

async fn get(
    client: &reqwest::Client,
    app: &TestApp,
    id: i64,
    range: Option<&str>,
) -> reqwest::Response {
    let mut request = client.get(app.url(&format!("/api/tracks/{id}/stream")));
    if let Some(range) = range {
        request = request.header(RANGE, range);
    }
    request.send().await.unwrap()
}

fn header(response: &reqwest::Response, name: reqwest::header::HeaderName) -> &str {
    response.headers()[name].to_str().unwrap()
}

#[tokio::test]
async fn the_whole_file_and_its_parts() {
    let app = TestApp::start().await;
    let bytes = library(&app).await;
    let (_, client) = app.user("anna", "listener").await;

    let whole = get(&client, &app, 1, None).await;
    assert_eq!(whole.status(), 200);
    assert_eq!(header(&whole, CONTENT_TYPE), "audio/flac");
    assert_eq!(header(&whole, ACCEPT_RANGES), "bytes");
    assert_eq!(header(&whole, CONTENT_LENGTH), SIZE.to_string());
    assert!(header(&whole, LAST_MODIFIED).ends_with(" GMT"));
    let etag = header(&whole, ETAG).to_owned();
    assert_eq!(whole.bytes().await.unwrap(), bytes);

    let parts = [
        ("bytes=0-99", 0, 99),
        ("bytes=100000-100999", 100_000, 100_999),
        ("bytes=150000-", 150_000, SIZE - 1),
        ("bytes=-100", SIZE - 100, SIZE - 1),
    ];
    for (range, start, end) in parts {
        let part = get(&client, &app, 1, Some(range)).await;
        assert_eq!(part.status(), 206, "{range}");
        assert_eq!(
            header(&part, CONTENT_RANGE),
            format!("bytes {start}-{end}/{SIZE}")
        );
        assert_eq!(header(&part, CONTENT_LENGTH), (end + 1 - start).to_string());
        assert_eq!(header(&part, CONTENT_TYPE), "audio/flac");
        assert_eq!(part.bytes().await.unwrap(), bytes[start..=end], "{range}");
    }

    for range in [format!("bytes={SIZE}-"), "bytes=9-3".to_owned()] {
        let refused = get(&client, &app, 1, Some(&range)).await;
        assert_eq!(refused.status(), 416, "{range}");
        assert_eq!(header(&refused, CONTENT_RANGE), format!("bytes */{SIZE}"));
        let error: Value = refused.json().await.unwrap();
        assert_eq!(error["error"]["code"], "range_not_satisfiable");
    }

    let url = app.url("/api/tracks/1/stream");
    let same = client
        .get(&url)
        .header(IF_NONE_MATCH, &etag)
        .send()
        .await
        .unwrap();
    assert_eq!(same.status(), 304);
    let old = client
        .get(&url)
        .header(RANGE, "bytes=0-9")
        .header(IF_RANGE, "\"old\"")
        .send()
        .await
        .unwrap();
    assert_eq!(old.status(), 200, "another version: the whole file");
    let head = client.head(&url).send().await.unwrap();
    assert_eq!(head.status(), 200);
    assert_eq!(header(&head, CONTENT_LENGTH), SIZE.to_string());
    assert!(head.bytes().await.unwrap().is_empty());
    app.stop().await;
}

#[tokio::test]
async fn only_a_listener_of_the_music_library_hears_present_tracks() {
    let app = TestApp::start().await;
    library(&app).await;

    let anonymous = get(&app.client, &app, 1, None).await;
    assert_eq!(anonymous.status(), 401);

    let (id, client) = app.user("bruno", "listener").await;
    sqlx::query("INSERT INTO disabled_tracks (user_id, track_id) VALUES (?, 3)")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let disabled = get(&client, &app, 3, None).await;
    assert_eq!(disabled.status(), 200, "Disattiva acts on the queues only");
    assert_eq!(header(&disabled, CONTENT_TYPE), "audio/mpeg");

    // Track 4 is missing; 99 does not exist; the file of track 2 went before the scan saw it.
    std::fs::remove_file(
        app.music_dir()
            .join("Miles Davis/Kind of Blue/02 Blue in Green.flac"),
    )
    .unwrap();
    for track in [4, 99, 2] {
        let absent = get(&client, &app, track, None).await;
        assert_eq!(absent.status(), 404, "track {track}");
        let error: Value = absent.json().await.unwrap();
        assert_eq!(error["error"]["code"], "not_found");
    }

    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let refused = get(&client, &app, 1, None).await;
    assert_eq!(refused.status(), 403);
    let error: Value = refused.json().await.unwrap();
    assert_eq!(error["error"]["code"], "forbidden_library");
    app.stop().await;
}

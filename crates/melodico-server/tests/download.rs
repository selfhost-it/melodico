//! Downloads of the original files: a track as an attachment, an album as a ZIP that
//! opens and holds the files as they are, and who may download them.

mod common;

use async_zip::base::read1::seek::ZipArchiveReader;
use common::TestApp;
use common::library::{load, write_files};
use futures_util::io::{AsyncReadExt as _, Cursor};
use reqwest::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, RANGE};
use serde_json::Value;

/// The library, with real bytes in the files of "Kind of Blue": "So What" holds more than two
/// chunks of 64 KiB. The bytes of its two files, by name in the ZIP.
async fn library(app: &TestApp) -> Vec<(String, Vec<u8>)> {
    load(&app.db).await;
    write_files(&app.music_dir());
    let album = app.music_dir().join("Miles Davis/Kind of Blue");
    let mut files = Vec::new();
    for (file, name, size) in [
        ("01 So What.flac", "01 - So What.flac", 150_000),
        ("02 Blue in Green.flac", "02 - Blue in Green.flac", 999),
    ] {
        let bytes: Vec<u8> = (0..size).map(|i| u8::try_from(i % 241).unwrap()).collect();
        std::fs::write(album.join(file), &bytes).unwrap();
        files.push((format!("Miles Davis - Kind of Blue/{name}"), bytes));
    }
    files
}

fn header(response: &reqwest::Response, name: reqwest::header::HeaderName) -> &str {
    response.headers()[name].to_str().unwrap()
}

/// The entries of `zip`, by name, with their bytes, read by a reader that checks every header,
/// size and CRC.
async fn unzip(zip: Vec<u8>) -> Vec<(String, Vec<u8>)> {
    let mut archive = ZipArchiveReader::open(Cursor::new(zip)).await.unwrap();
    let names: Vec<String> = archive
        .cdrs()
        .iter()
        .map(|cdr| cdr.insecure_file_name.as_str().expect("UTF-8").to_owned())
        .collect();
    let mut entries = Vec::new();
    for (index, name) in names.into_iter().enumerate() {
        let mut file = archive.file(index).await.unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).await.unwrap();
        entries.push((name, bytes));
    }
    entries
}

#[tokio::test]
async fn a_track_downloads_as_an_attachment() {
    let app = TestApp::start().await;
    let files = library(&app).await;
    let (_, client) = app.user("anna", "user").await;
    let url = app.url("/api/tracks/1/download");

    let whole = client.get(&url).send().await.unwrap();
    assert_eq!(whole.status(), 200);
    assert_eq!(header(&whole, CONTENT_TYPE), "audio/flac");
    assert_eq!(
        header(&whole, CONTENT_DISPOSITION),
        "attachment; filename=\"01 - So What.flac\"; filename*=UTF-8''01%20-%20So%20What.flac"
    );
    assert_eq!(whole.bytes().await.unwrap(), files[0].1);

    let part = client
        .get(&url)
        .header(RANGE, "bytes=10-19")
        .send()
        .await
        .unwrap();
    assert_eq!(part.status(), 206, "a download resumes");
    assert_eq!(part.bytes().await.unwrap(), files[0].1[10..20]);
    app.stop().await;
}

#[tokio::test]
async fn an_album_downloads_as_a_zip_of_its_files() {
    let app = TestApp::start().await;
    let files = library(&app).await;
    let (_, client) = app.user("bruno", "user").await;

    let zip = client
        .get(app.url("/api/albums/1/download"))
        .send()
        .await
        .unwrap();
    assert_eq!(zip.status(), 200);
    assert_eq!(header(&zip, CONTENT_TYPE), "application/zip");
    assert_eq!(header(&zip, CACHE_CONTROL), "private");
    assert_eq!(
        header(&zip, CONTENT_DISPOSITION),
        "attachment; filename=\"Miles Davis - Kind of Blue.zip\"; \
         filename*=UTF-8''Miles%20Davis%20-%20Kind%20of%20Blue.zip"
    );
    assert_eq!(unzip(zip.bytes().await.unwrap().to_vec()).await, files);

    // Album 3 has only a missing track; 99 does not exist.
    for album in [3, 99] {
        let absent = client
            .get(app.url(&format!("/api/albums/{album}/download")))
            .send()
            .await
            .unwrap();
        assert_eq!(absent.status(), 404, "album {album}");
        let error: Value = absent.json().await.unwrap();
        assert_eq!(error["error"]["code"], "not_found");
    }
    app.stop().await;
}

#[tokio::test]
async fn shutdown_fails_an_album_download_in_progress() {
    let app = TestApp::start().await;
    library(&app).await;
    // 256 MiB, sparse: the ZIP cannot be sent whole before the shutdown.
    let file = app
        .music_dir()
        .join("Miles Davis/Kind of Blue/01 So What.flac");
    std::fs::File::create(file)
        .unwrap()
        .set_len(256 << 20)
        .unwrap();
    let (_, client) = app.user("anna", "user").await;
    let mut zip = client
        .get(app.url("/api/albums/1/download"))
        .send()
        .await
        .unwrap();
    assert_eq!(zip.status(), 200);
    zip.chunk().await.unwrap().expect("a first chunk");

    app.state.stopping.cancel();
    let end = loop {
        match zip.chunk().await {
            Ok(Some(_)) => {}
            other => break other,
        }
    };
    assert!(
        end.is_err(),
        "the download ends with an error, not as whole"
    );
    app.stop().await;
}

#[tokio::test]
async fn only_users_with_the_permission_download() {
    let app = TestApp::start().await;
    library(&app).await;
    let paths = ["/api/tracks/1/download", "/api/albums/1/download"];

    let (listener, listening) = app.user("carla", "listener").await;
    let (user, using) = app.user("dario", "user").await;
    for path in paths {
        assert_eq!(app.get(path).await.status(), 401, "{path}");
        let response = listening.get(app.url(path)).send().await.unwrap();
        assert_eq!(
            code(response).await,
            (403, "forbidden_permission".to_owned()),
            "{path}"
        );
    }

    // An override gives the permission to the listener, and takes it from the user.
    set(
        &app,
        listener,
        "perm_overrides",
        r#"{"download_originals": true}"#,
    )
    .await;
    set(
        &app,
        user,
        "perm_overrides",
        r#"{"download_originals": false}"#,
    )
    .await;
    for path in paths {
        let response = listening.get(app.url(path)).send().await.unwrap();
        assert_eq!(response.status(), 200, "{path}");
        let response = using.get(app.url(path)).send().await.unwrap();
        assert_eq!(
            code(response).await,
            (403, "forbidden_permission".to_owned()),
            "{path}"
        );
    }

    set(&app, listener, "lib_music", "0").await;
    for path in paths {
        let response = listening.get(app.url(path)).send().await.unwrap();
        assert_eq!(
            code(response).await,
            (403, "forbidden_library".to_owned()),
            "{path}"
        );
    }
    app.stop().await;
}

/// The status and error code of a refused `response`.
async fn code(response: reqwest::Response) -> (u16, String) {
    let status = response.status().as_u16();
    let error: Value = response.json().await.unwrap();
    (status, error["error"]["code"].as_str().unwrap().to_owned())
}

/// Sets `column`, one of ours, of the user `id`.
async fn set(app: &TestApp, id: i64, column: &str, value: &str) {
    let sql = format!("UPDATE users SET {column} = ? WHERE id = ?");
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(value)
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
}

//! The local archive of Deezer data against a fake server (wiremock): a saved album, artist or
//! image is not asked again, and a damaged file is downloaded again.

use std::path::{Path, PathBuf};

use melodico_core::db::testing::temp_db;
use melodico_providers::deezer::models::{Album, Artist};
use melodico_providers::deezer::{Archive, Deezer, Error};
use serde_json::{Value, json};
use url::Url;
use wiremock::matchers::{path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The recorded album with two discs.
const ALBUM: u64 = 12_047_934;

/// A JPEG as far as the archive checks: the start and end markers.
const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 0xFF, 0xD9];

fn fixture(name: &str) -> Value {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/deezer/{name}.json"));
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

/// An archive filled from `server`: the guard of its temporary folder (keep it as long as the
/// archive), its folder, the archive.
async fn archive(server: &MockServer) -> (impl Sized, PathBuf, Archive) {
    let (data_dir, db) = temp_db().await;
    let dir = data_dir.path().join("deezer");
    let deezer = Deezer::new(db, Url::parse(&server.uri()).unwrap()).unwrap();
    (data_dir, dir.clone(), Archive::new(deezer, dir))
}

/// Answers `/album/12047934` and its tracks, each once at most.
async fn mount_album(server: &MockServer) {
    Mock::given(path("/album/12047934"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("album-12047934")))
        .expect(1)
        .mount(server)
        .await;
    Mock::given(path("/album/12047934/tracks"))
        .and(query_param("limit", "500"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("album-12047934-tracks")))
        .expect(1)
        .mount(server)
        .await;
}

async fn mount_image(server: &MockServer, at: &str, body: &[u8], times: u64) {
    Mock::given(path(at))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
        .expect(times)
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_saved_album_is_not_asked_again() {
    let server = MockServer::start().await;
    mount_album(&server).await;
    let (_db, dir, archive) = archive(&server).await;

    let (album, tracks) = archive.album(ALBUM).await.unwrap();
    assert_eq!(album.title, "The Beatles (Remastered 2009)");
    assert_eq!(tracks.len(), 30, "both discs, not the first 25 tracks");
    assert_eq!(archive.album(ALBUM).await.unwrap(), (album, tracks));

    let saved: Value =
        serde_json::from_slice(&std::fs::read(dir.join("albums/12047934.json")).unwrap()).unwrap();
    assert_eq!(saved["upc"], "602547670175", "the raw answer, every field");
    assert_eq!(saved["tracks"], fixture("album-12047934-tracks"));
}

/// Answers `/album/12047934`, and its tracks at `index` with `tracks` out of `total`.
async fn mount_tracks_page(server: &MockServer, index: &str, tracks: &[Value], total: usize) {
    Mock::given(path("/album/12047934/tracks"))
        .and(query_param("index", index))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"data": tracks, "total": total})),
        )
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_long_album_is_asked_page_after_page() {
    let server = MockServer::start().await;
    Mock::given(path("/album/12047934"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("album-12047934")))
        .mount(&server)
        .await;
    let all = fixture("album-12047934-tracks")["data"]
        .as_array()
        .unwrap()
        .clone();
    mount_tracks_page(&server, "0", &all[..20], 30).await;
    mount_tracks_page(&server, "20", &all[20..], 30).await;
    let (_db, dir, archive) = archive(&server).await;

    let (_, tracks) = archive.album(ALBUM).await.unwrap();
    assert_eq!(tracks.len(), 30, "both pages");
    let saved: Value =
        serde_json::from_slice(&std::fs::read(dir.join("albums/12047934.json")).unwrap()).unwrap();
    assert_eq!(saved["tracks"], fixture("album-12047934-tracks"));
}

#[tokio::test]
async fn a_track_list_shorter_than_its_total_is_not_saved() {
    let server = MockServer::start().await;
    Mock::given(path("/album/12047934"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("album-12047934")))
        .mount(&server)
        .await;
    let all = fixture("album-12047934-tracks")["data"]
        .as_array()
        .unwrap()
        .clone();
    mount_tracks_page(&server, "0", &all[..20], 600).await;
    mount_tracks_page(&server, "20", &[], 600).await;
    let (_db, dir, archive) = archive(&server).await;

    assert!(matches!(archive.album(ALBUM).await, Err(Error::Invalid(_))));
    assert!(!dir.join("albums/12047934.json").exists());
}

#[tokio::test]
async fn a_saved_artist_is_not_asked_again() {
    let server = MockServer::start().await;
    Mock::given(path("/artist/27"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("artist-27")))
        .expect(1)
        .mount(&server)
        .await;
    let (_db, dir, archive) = archive(&server).await;
    let artist = archive.artist(27).await.unwrap();
    assert_eq!(artist.name, "Daft Punk");
    assert_eq!(archive.artist(27).await.unwrap(), artist);
    assert_eq!(
        std::fs::read(dir.join("artists/27.json")).unwrap(),
        fixture("artist-27").to_string().into_bytes()
    );
}

#[tokio::test]
async fn a_damaged_album_is_downloaded_again() {
    let server = MockServer::start().await;
    mount_album(&server).await;
    let (_db, dir, archive) = archive(&server).await;
    std::fs::create_dir_all(dir.join("albums")).unwrap();
    std::fs::write(
        dir.join("albums/12047934.json"),
        b"{\"id\": 12047934, \"tit",
    )
    .unwrap();

    let (album, _) = archive.album(ALBUM).await.unwrap();
    assert_eq!(album.id, ALBUM);
    // Saved again: the second call asks nothing (expect(1) above).
    archive.album(ALBUM).await.unwrap();
}

#[tokio::test]
async fn a_saved_cover_or_picture_is_not_downloaded_again() {
    let server = MockServer::start().await;
    mount_image(&server, "/cover.jpg", JPEG, 1).await;
    mount_image(&server, "/picture.jpg", JPEG, 1).await;
    let (_db, dir, archive) = archive(&server).await;
    let mut album: Album = serde_json::from_value(fixture("album-12047934")).unwrap();
    album.cover_xl = Some(format!("{}/cover.jpg", server.uri()));
    let artist = Artist {
        id: 27,
        name: "Daft Punk".to_owned(),
        picture_xl: Some(format!("{}/picture.jpg", server.uri())),
        nb_album: 9,
    };

    for _ in 0..2 {
        let cover = archive.cover(&album).await.unwrap().unwrap();
        assert_eq!(cover, dir.join("covers/12047934.jpg"));
        assert_eq!(std::fs::read(cover).unwrap(), JPEG);
        let picture = archive.picture(&artist).await.unwrap().unwrap();
        assert_eq!(picture, dir.join("artists/27.jpg"));
        assert_eq!(std::fs::read(picture).unwrap(), JPEG);
    }
}

#[tokio::test]
async fn a_damaged_cover_is_downloaded_again() {
    let server = MockServer::start().await;
    mount_image(&server, "/cover.jpg", JPEG, 1).await;
    let (_db, dir, archive) = archive(&server).await;
    let mut album: Album = serde_json::from_value(fixture("album-12047934")).unwrap();
    album.cover_xl = Some(format!("{}/cover.jpg", server.uri()));
    let file = dir.join("covers/12047934.jpg");
    std::fs::create_dir_all(dir.join("covers")).unwrap();
    std::fs::write(&file, &JPEG[..4]).unwrap();

    assert_eq!(archive.cover(&album).await.unwrap(), Some(file.clone()));
    assert_eq!(std::fs::read(file).unwrap(), JPEG);
}

#[tokio::test]
async fn an_image_that_is_not_a_jpeg_is_not_saved() {
    let server = MockServer::start().await;
    mount_image(&server, "/cover.jpg", b"<html>not found</html>", 1).await;
    let (_db, dir, archive) = archive(&server).await;
    let mut album: Album = serde_json::from_value(fixture("album-12047934")).unwrap();
    album.cover_xl = Some(format!("{}/cover.jpg", server.uri()));

    assert!(matches!(
        archive.cover(&album).await,
        Err(Error::Invalid(_))
    ));
    assert!(!dir.join("covers/12047934.jpg").exists());
}

#[tokio::test]
async fn an_album_without_a_cover_has_none() {
    let server = MockServer::start().await;
    let (_db, _dir, archive) = archive(&server).await;
    let mut album: Album = serde_json::from_value(fixture("album-12047934")).unwrap();
    album.cover_xl = None;
    assert_eq!(archive.cover(&album).await.unwrap(), None);
}

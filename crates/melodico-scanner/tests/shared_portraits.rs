mod common;
use common::{Lib, tags};
use melodico_core::settings::{
    self,
    storage::{Category, Destination},
};
use melodico_scanner::{Scope, artists, artists::portraits, covers};
use serde_json::json;
use std::{fs, os::unix::fs::symlink, path::Path};

const UUID: &str = "41e5cbaa-7032-48f6-85d5-de37d3816ecd";
const PHOTO: &str = ".melodico/artists/41e5cbaa-7032-48f6-85d5-de37d3816ecd/artist.jpg";

async fn library() -> (Lib, i64) {
    let lib = Lib::new().await;
    for (album, hz) in [("A", 440), ("B", 550)] {
        lib.add(
            &format!("{album}/1.flac"),
            hz,
            1,
            &tags("Sea", "Paper Coast", album),
        );
        let doc = json!({"format":"melodico","schemaVersion":2,"type":"album",
            "album":{}, "artist":{"id":UUID}});
        fs::write(lib.path(album).join("melodico.json"), doc.to_string()).unwrap();
    }
    lib.scan().await;
    let id = lib
        .count("SELECT album_artist_id FROM albums WHERE track_count=1")
        .await;
    assert_eq!(
        lib.count("SELECT count(DISTINCT album_artist_id) FROM albums WHERE track_count=1")
            .await,
        1
    );
    (lib, id)
}

fn picture(path: &Path, color: &str) -> Vec<u8> {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    synthlib::image::write(color, path).unwrap();
    fs::read(path).unwrap()
}

async fn enabled(lib: &Lib) {
    settings::save(
        &lib.db,
        &[Category::ArtistPhotos.setting(Destination::Album)],
    )
    .await
    .unwrap();
}

async fn select(lib: &Lib, id: i64, image: i64, bytes: &[u8]) {
    let mut tx = lib.db.begin_write().await.unwrap();
    sqlx::query("UPDATE artists SET image_ref=? WHERE id=?")
        .bind(image.to_string())
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    portraits::select(
        &mut tx,
        id,
        image,
        &covers::hash(bytes),
        "2025-01-03T00:00:00Z",
        None,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    artists::propagate(&lib.db, &lib.root, Some(lib.data_dir()), None, || false)
        .await
        .unwrap();
}

async fn local(lib: &Lib, id: i64, bytes: &[u8]) {
    let hash = covers::hash(bytes);
    let selected = melodico_core::library::artists::image_ref(&lib.db, id)
        .await
        .unwrap();
    assert_eq!(selected, Some(format!("local-{hash}")));
    let folders = portraits::locations(&lib.db, id, &hash).await.unwrap();
    assert_eq!(portraits::local(&lib.root, &folders, &hash).unwrap(), bytes);
}

#[tokio::test]
async fn one_copy_for_two_albums_with_its_own_setting_and_archival_fallback() {
    let (lib, id) = library().await;
    let files = lib.data_dir().join("deezer/artists");
    let image = picture(&files.join("42.jpg"), "#409010");
    settings::save(
        &lib.db,
        &[Category::MusicCovers.setting(Destination::Album)],
    )
    .await
    .unwrap();
    select(&lib, id, 42, &image).await;
    assert!(!lib.path(PHOTO).exists());
    enabled(&lib).await;
    lib.scan().await;
    assert!(!lib.path(PHOTO).exists());
    select(&lib, id, 42, &image).await;
    assert_eq!(fs::read(lib.path(PHOTO)).unwrap(), image);
    assert_eq!(
        lib.count("SELECT count(*) FROM shared_portraits WHERE managed=hash AND NOT pending")
            .await,
        1
    );
    assert_eq!(
        lib.count("SELECT count(*) FROM artist_updates WHERE portrait")
            .await,
        0
    );
    for album in ["A", "B"] {
        assert!(!lib.path(album).join("artist.jpg").exists());
    }
    fs::remove_file(files.join("42.jpg")).unwrap();
    let hash = portraits::archive_hash(&lib.db, id, "42")
        .await
        .unwrap()
        .unwrap();
    let folders = portraits::locations(&lib.db, id, &hash).await.unwrap();
    assert_eq!(portraits::local(&lib.root, &folders, &hash).unwrap(), image);
    settings::save(
        &lib.db,
        &[Category::ArtistPhotos.setting(Destination::Data)],
    )
    .await
    .unwrap();
    let next = picture(&files.join("43.jpg"), "#104090");
    select(&lib, id, 43, &next).await;
    lib.scan().await;
    assert_eq!(fs::read(lib.path(PHOTO)).unwrap(), image);
    assert_eq!(
        melodico_core::library::artists::image_ref(&lib.db, id)
            .await
            .unwrap()
            .as_deref(),
        Some("43")
    );
}

#[tokio::test]
async fn scan_prefers_a_valid_shared_portrait_then_falls_back_to_an_older_album() {
    let (lib, id) = library().await;
    let old = picture(&lib.path("B/artist.jpg"), "#5533cc");
    enabled(&lib).await;
    lib.scan().await;
    local(&lib, id, &old).await;
    assert!(!lib.path(PHOTO).exists());
    let new = picture(&lib.path(PHOTO), "#22bbbb");
    lib.scan().await;
    local(&lib, id, &new).await;
    let scope = Scope::partial([PHOTO.to_owned()]);
    fs::remove_file(lib.path(PHOTO)).unwrap();
    melodico_scanner::scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
        .await
        .unwrap();
    local(&lib, id, &old).await;
    fs::write(lib.path(PHOTO), b"invalid image").unwrap();
    lib.scan().await;
    local(&lib, id, &old).await;
    assert_eq!(fs::read(lib.path(PHOTO)).unwrap(), b"invalid image");
    assert_eq!(fs::read(lib.path("B/artist.jpg")).unwrap(), old);
}

#[tokio::test]
async fn identical_bytes_never_grant_ownership_of_a_personal_file() {
    let (lib, id) = library().await;
    let files = lib.data_dir().join("deezer/artists");
    let a = picture(&files.join("42.jpg"), "#094283");
    let b = picture(&files.join("43.jpg"), "#225544");
    fs::create_dir_all(lib.path(PHOTO).parent().unwrap()).unwrap();
    fs::write(lib.path(PHOTO), &a).unwrap();
    enabled(&lib).await;
    select(&lib, id, 42, &a).await;
    lib.scan().await;
    assert_eq!(
        lib.count("SELECT count(*) FROM shared_portraits WHERE managed IS NOT NULL")
            .await,
        0
    );
    select(&lib, id, 43, &b).await;
    assert_eq!(
        lib.count("SELECT count(*) FROM shared_portraits WHERE conflict")
            .await,
        1
    );
    assert_eq!(fs::read(lib.path(PHOTO)).unwrap(), a);
    fs::remove_file(lib.path(PHOTO)).unwrap();
    lib.scan().await;
    assert_eq!(
        lib.count("SELECT count(*) FROM shared_portraits WHERE conflict")
            .await,
        1
    );
    fs::write(lib.path(PHOTO), &b).unwrap();
    lib.scan().await;
    assert_eq!(
        lib.count("SELECT count(*) FROM shared_portraits WHERE conflict OR managed IS NOT NULL")
            .await,
        0
    );
    select(&lib, id, 42, &a).await;
    assert_eq!(fs::read(lib.path(PHOTO)).unwrap(), b);
}

#[tokio::test]
async fn a_link_inside_the_music_root_cannot_redirect_a_read_or_write() {
    for directory in [false, true] {
        let (lib, id) = library().await;
        let outside = tempfile::tempdir().unwrap();
        let other = outside.path().join("artist.jpg");
        let target = lib.path(PHOTO);
        let folder = target.parent().unwrap();
        if directory {
            fs::create_dir_all(folder.parent().unwrap()).unwrap();
            symlink(outside.path(), folder).unwrap();
        } else {
            fs::create_dir_all(folder).unwrap();
            symlink(&other, &target).unwrap();
        }
        let original = picture(&other, "#2266aa");
        lib.scan().await;
        assert!(
            melodico_core::library::artists::image_ref(&lib.db, id)
                .await
                .unwrap()
                .is_none()
        );
        enabled(&lib).await;
        let bytes = picture(&lib.data_dir().join("deezer/artists/42.jpg"), "#110020");
        select(&lib, id, 42, &bytes).await;
        assert_eq!(fs::read(&other).unwrap(), original);
        assert_eq!(
            lib.count("SELECT count(*) FROM shared_portraits WHERE conflict")
                .await,
            1
        );
    }
}

#[tokio::test]
async fn a_disputed_local_portrait_is_not_an_export_source() {
    let (lib, id) = library().await;
    let old = picture(&lib.path("A/artist.jpg"), "#5533cc");
    lib.scan().await;
    local(&lib, id, &old).await;
    picture(&lib.path("B/artist.jpg"), "#2288bb");
    lib.scan().await;
    let estimate = melodico_scanner::transfer::preview(
        &lib.db,
        &lib.root,
        lib.data_dir(),
        &[Category::ArtistPhotos],
    )
    .await
    .unwrap();
    assert_eq!(estimate[0].counts.conflicts, 1);
    assert!(!lib.path(PHOTO).exists());
    enabled(&lib).await;
    let chosen = picture(&lib.data_dir().join("deezer/artists/42.jpg"), "#409010");
    select(&lib, id, 42, &chosen).await;
    assert_eq!(fs::read(lib.path(PHOTO)).unwrap(), chosen);
}

//! The cover of each album: the Deezer cover the import chose, then an image in the
//! folder, then the picture embedded in the first track, then none; chosen again when the folder
//! image changes.

mod common;

use std::fs;

use common::{Lib, tags};
use melodico_scanner::covers;

type Cover = (String, Option<String>, Option<String>);

/// The source, reference and hash of the cover of the album in `dir`.
async fn cover(lib: &Lib, dir: &str) -> Cover {
    sqlx::query_as(
        "SELECT a.cover_source, a.cover_ref, a.cover_hash
         FROM albums a JOIN folders f ON f.id = a.folder_id WHERE f.path = ?",
    )
    .bind(dir)
    .fetch_one(lib.db.read())
    .await
    .unwrap()
}

/// A track at `path`, with a JPEG of `color` embedded if given.
fn track(lib: &Lib, path: &str, picture: Option<&str>) {
    let tags = tags("Uno", "Pittori", "Quadri");
    lib.add(path, 440, 1, &tags);
    if let Some(color) = picture {
        let file = lib.path(path);
        let jpeg = synthlib::image::jpeg(color, &file).unwrap();
        synthlib::tags::write(&file, &tags, Some(jpeg)).unwrap();
    }
}

/// An image of `color` at `path`, and the hash of its content.
fn image(lib: &Lib, path: &str, color: &str) -> String {
    synthlib::image::write(color, &lib.path(path)).unwrap();
    covers::hash(&fs::read(lib.path(path)).unwrap())
}

/// The dominant color of the album in `dir`.
async fn color(lib: &Lib, dir: &str) -> Option<String> {
    sqlx::query_scalar(
        "SELECT a.dominant_color FROM albums a JOIN folders f ON f.id = a.folder_id
         WHERE f.path = ?",
    )
    .bind(dir)
    .fetch_one(lib.db.read())
    .await
    .unwrap()
}

/// Whether the colors `#rrggbb` differ by at most 6 in each channel, as JPEG changes them.
fn close(a: &str, b: &str) -> bool {
    let channels = |hex: &str| -> Vec<u8> {
        (1..7)
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    };
    channels(a)
        .iter()
        .zip(channels(b))
        .all(|(a, b)| a.abs_diff(b) <= 6)
}

fn embedded(lib: &Lib, path: &str) -> String {
    covers::hash(&covers::embedded(&lib.path(path)).unwrap())
}

#[tokio::test]
async fn a_folder_image_wins_over_the_embedded_picture() {
    let lib = Lib::new().await;
    track(&lib, "A/01.flac", Some("#a02020"));
    let hash = image(&lib, "A/Cover.PNG", "#20a020");
    lib.scan().await;
    let want = (
        "folder".to_owned(),
        Some("A/Cover.PNG".to_owned()),
        Some(hash),
    );
    assert_eq!(cover(&lib, "A").await, want);
    let color = color(&lib, "A").await.unwrap();
    assert!(close(&color, "#20a020"), "{color}");
}

#[tokio::test]
async fn an_image_that_does_not_decode_is_no_cover() {
    let lib = Lib::new().await;
    track(&lib, "A/01.flac", Some("#a02020"));
    fs::write(lib.path("A/cover.jpg"), b"not a JPEG").unwrap();
    lib.scan().await;
    assert_eq!(cover(&lib, "A").await.0, "embedded");
    let color = color(&lib, "A").await.unwrap();
    assert!(close(&color, "#a02020"), "{color}");
}

#[tokio::test]
async fn without_a_folder_image_the_first_track_gives_its_picture() {
    let lib = Lib::new().await;
    track(&lib, "A/01.flac", Some("#a02020"));
    track(&lib, "A/02.flac", None);
    // Only the first track counts.
    track(&lib, "B/01.flac", None);
    track(&lib, "B/02.flac", Some("#a02020"));
    lib.scan().await;
    let hash = embedded(&lib, "A/01.flac");
    let want = (
        "embedded".to_owned(),
        Some("A/01.flac".to_owned()),
        Some(hash),
    );
    assert_eq!(cover(&lib, "A").await, want);
    assert_eq!(cover(&lib, "B").await, ("none".to_owned(), None, None));
    assert_eq!(color(&lib, "B").await, None);
}

#[tokio::test]
async fn an_album_without_images_has_no_cover() {
    let lib = Lib::new().await;
    track(&lib, "A/01.flac", None);
    image(&lib, "A/back.jpg", "#20a020");
    lib.scan().await;
    assert_eq!(cover(&lib, "A").await, ("none".to_owned(), None, None));
}

#[tokio::test]
async fn the_cover_is_chosen_again_when_the_folder_changes() {
    let lib = Lib::new().await;
    track(&lib, "A/01.flac", Some("#a02020"));
    lib.scan().await;
    assert_eq!(cover(&lib, "A").await.0, "embedded");

    let hash = image(&lib, "A/folder.jpg", "#20a020");
    lib.scan().await;
    let want = (
        "folder".to_owned(),
        Some("A/folder.jpg".to_owned()),
        Some(hash),
    );
    assert_eq!(cover(&lib, "A").await, want);

    fs::remove_file(lib.path("A/folder.jpg")).unwrap();
    lib.scan().await;
    assert_eq!(cover(&lib, "A").await.0, "embedded");
}

#[tokio::test]
async fn an_image_rewritten_in_place_is_read_again() {
    let lib = Lib::new().await;
    track(&lib, "A/01.flac", None);
    image(&lib, "A/cover.jpg", "#a02020");
    lib.scan().await;
    let folder = fs::metadata(lib.path("A")).unwrap().modified().unwrap();

    let hash = image(&lib, "A/cover.jpg", "#2020a0");
    // The time of the folder says nothing of a file rewritten in it.
    fs::File::open(lib.path("A"))
        .unwrap()
        .set_modified(folder)
        .unwrap();
    lib.scan().await;
    assert_eq!(cover(&lib, "A").await.2, Some(hash));
    let color = color(&lib, "A").await.unwrap();
    assert!(close(&color, "#2020a0"), "{color}");
}

#[tokio::test]
async fn an_album_scanned_before_covers_existed_gets_its_cover() {
    let lib = Lib::new().await;
    track(&lib, "A/01.flac", None);
    let hash = image(&lib, "A/cover.jpg", "#20a020");
    lib.scan().await;
    // What a scan by a version without covers left.
    lib.exec(
        "UPDATE albums SET cover_source = 'none', cover_ref = NULL, cover_hash = NULL,
                           dominant_color = NULL,
                           file_values = json_remove(file_values, '$.cover_source', '$.cover_ref',
                                                     '$.cover_hash', '$.dominant_color',
                                                     '$.cover_stamp')",
    )
    .await;
    lib.scan().await;
    let want = (
        "folder".to_owned(),
        Some("A/cover.jpg".to_owned()),
        Some(hash),
    );
    assert_eq!(cover(&lib, "A").await, want);
    assert!(color(&lib, "A").await.is_some());
}

#[tokio::test]
async fn the_deezer_cover_the_import_chose_wins() {
    let lib = Lib::new().await;
    track(&lib, "A/01.flac", None);
    image(&lib, "A/cover.jpg", "#20a020");
    lib.scan().await;
    // What an import from Deezer writes.
    lib.exec(
        r##"UPDATE albums SET deezer_album_id = 302127,
              override_values = '{"cover_source":"deezer","cover_ref":"302127","cover_hash":"d0",
                                  "dominant_color":"#102030"}',
              cover_source = 'deezer', cover_ref = '302127', cover_hash = 'd0',
              dominant_color = '#102030'"##,
    )
    .await;
    fs::remove_file(lib.path("A/cover.jpg")).unwrap();
    let hash = image(&lib, "A/front.webp", "#2020a0");
    lib.scan().await;
    let want = (
        "deezer".to_owned(),
        Some("302127".to_owned()),
        Some("d0".to_owned()),
    );
    assert_eq!(cover(&lib, "A").await, want);
    assert_eq!(color(&lib, "A").await.as_deref(), Some("#102030"));
    // The files' cover is kept apart, for "Restore from files".
    let files: (String, String) = sqlx::query_as(
        "SELECT json_extract(file_values, '$.cover_ref'), json_extract(file_values, '$.cover_hash')
         FROM albums",
    )
    .fetch_one(lib.db.read())
    .await
    .unwrap();
    assert_eq!(files, ("A/front.webp".to_owned(), hash));
}

async fn scan_folders(lib: &Lib, folders: &[&str]) -> melodico_scanner::Report {
    let scope = melodico_scanner::Scope::partial(folders.iter().map(|s| (*s).into()));
    melodico_scanner::scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
        .await
        .unwrap()
}

async fn saved(lib: &Lib) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT json_array(id, cover_source, cover_ref, cover_hash, dominant_color,
                           json_extract(file_values, '$.cover_stamp'))
         FROM albums ORDER BY id",
    )
    .fetch_all(lib.db.read())
    .await
    .unwrap()
}

/// Force a fresh choice on a full scan of the same files, including the image and color.
async fn check_full(lib: &Lib) {
    let partial = saved(lib).await;
    lib.exec("UPDATE albums SET file_values = json_remove(file_values, '$.cover_stamp')")
        .await;
    lib.scan().await;
    assert_eq!(saved(lib).await, partial);
}

#[tokio::test]
async fn a_disc_edit_and_an_album_rename_update_the_parent_cover() {
    let lib = Lib::new().await;
    track(&lib, "A/CD1/01.flac", Some("#a02020"));
    track(&lib, "A/CD2/01.flac", None);
    track(&lib, "AB/01.flac", None);
    lib.scan().await;

    // The album itself is outside the walk. Its second disc was touched.
    let hash = image(&lib, "A/cover.jpg", "#20a020");
    lib.retag("A/CD2/01.flac", &tags("Changed", "Pittori", "Quadri"));
    assert_eq!(scan_folders(&lib, &["A/CD2"]).await.changed, 1);
    assert_eq!(cover(&lib, "A").await.2, Some(hash));
    check_full(&lib).await;

    lib.rename("A", "B");
    assert_eq!(scan_folders(&lib, &["A", "B"]).await.moved, 2);
    assert_eq!(cover(&lib, "B").await.1.as_deref(), Some("B/cover.jpg"));
    check_full(&lib).await;

    let hash = image(&lib, "B/front.png", "#2020a0");
    fs::remove_file(lib.path("B/cover.jpg")).unwrap();
    scan_folders(&lib, &["B"]).await;
    assert_eq!(cover(&lib, "B").await.2, Some(hash));
    check_full(&lib).await;

    fs::remove_file(lib.path("B/front.png")).unwrap();
    scan_folders(&lib, &["B"]).await;
    let back = cover(&lib, "B").await;
    assert_eq!(back.0, "embedded");
    assert_eq!(back.2, Some(embedded(&lib, "B/CD1/01.flac")));
    check_full(&lib).await;
}

struct Cancel;

impl melodico_scanner::progress::Observer for Cancel {
    fn report(&self, _: melodico_core::jobs::Progress) {}

    fn cancelled(&self) -> bool {
        true
    }
}

#[tokio::test]
async fn a_cancelled_partial_cover_update_resumes_only_in_its_folder() {
    let lib = Lib::new().await;
    track(&lib, "A/01.flac", None);
    track(&lib, "AB/01.flac", None);
    lib.scan().await;
    let hash = image(&lib, "A/front.png", "#20a020");
    image(&lib, "AB/front.png", "#2020a0");
    let scope = melodico_scanner::Scope::partial(["A".into()]);
    let complete = covers::update(
        &lib.db,
        &lib.root,
        &scope,
        &std::collections::BTreeSet::new(),
        &Cancel,
    )
    .await
    .unwrap();
    assert!(!complete);
    let unstamped =
        "SELECT COUNT(*) FROM albums WHERE json_extract(file_values, '$.cover_stamp') IS NULL";
    assert_eq!(lib.count(unstamped).await, 1);
    scan_folders(&lib, &["A"]).await;
    assert_eq!(cover(&lib, "A").await.2, Some(hash));
    assert_eq!(lib.count(unstamped).await, 0);
    assert_eq!(cover(&lib, "AB").await.0, "none");
}

#[tokio::test]
async fn a_cover_that_could_not_be_read_is_chosen_again_at_the_next_scan() {
    use std::os::unix::fs::PermissionsExt;

    let lib = Lib::new().await;
    track(&lib, "A/01.flac", Some("#a02020"));
    track(&lib, "A/02.flac", None);
    track(&lib, "B/01.flac", None);
    lib.scan().await;
    let before = cover(&lib, "A").await;
    assert_eq!(before.0, "embedded");

    let hash = image(&lib, "B/cover.jpg", "#20a020");
    let files = [lib.path("A/01.flac"), lib.path("B/cover.jpg")];
    let mode = |bits: u32| {
        for file in &files {
            fs::set_permissions(file, fs::Permissions::from_mode(bits)).unwrap();
        }
    };
    mode(0o000);
    if fs::read(&files[0]).is_ok() {
        return; // root reads every file
    }
    // Another track changed: the cover of A is chosen again too.
    lib.retag("A/02.flac", &tags("Due", "Pittori", "Quadri"));
    lib.scan().await;
    let unstamped =
        "SELECT COUNT(*) FROM albums WHERE json_extract(file_values, '$.cover_stamp') IS NULL";
    let during = (cover(&lib, "A").await, lib.count(unstamped).await);
    mode(0o644);
    lib.scan().await;
    assert_eq!(cover(&lib, "A").await, before);
    assert_eq!(cover(&lib, "B").await.2, Some(hash));
    assert_eq!(lib.count(unstamped).await, 0);
    // Meanwhile A kept its cover, and both albums waited for another choice.
    assert_eq!(during, (before, 2));
}

#[tokio::test]
async fn an_unreadable_subfolder_keeps_its_tracks_and_recovers_its_cover() {
    use std::os::unix::fs::PermissionsExt;

    let lib = Lib::new().await;
    track(&lib, "A/01.flac", None);
    track(&lib, "B/01.flac", None);
    let hash = image(&lib, "A/cover.jpg", "#20a020");
    lib.scan().await;
    let dir = lib.path("A");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).unwrap();
    let readable = fs::read_dir(&dir).is_ok();
    let report = scan_folders(&lib, &["A"]).await;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    if !readable {
        assert_eq!((report.failed, report.missing), (1, 0));
    }
    scan_folders(&lib, &["A"]).await;
    assert_eq!(cover(&lib, "A").await.2, Some(hash));
    check_full(&lib).await;
}

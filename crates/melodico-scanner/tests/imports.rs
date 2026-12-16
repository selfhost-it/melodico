//! A Deezer import and "Restore from files" on a scanned library: the imported
//! values win over those of the files, a scan keeps them, a restore brings back exactly what the
//! files gave, and the music files are never touched.

mod common;

use common::{Lib, tags};
use melodico_scanner::covers::Cover;
use melodico_scanner::imports::{self, Artist, Import, Track};
use sha2::{Digest, Sha256};
use synthlib::catalog::Tags;

const DIR: &str = "Halcyon Drive/Neon Tide";
const FILES: [&str; 3] = [
    "01 Signal Fires.flac",
    "02 Glasswater.flac",
    "traccia3.flac",
];

/// An album of three files: two tagged, one without tags.
async fn library() -> Lib {
    let lib = Lib::new().await;
    for (at, (name, title)) in FILES.iter().zip(["Signal Fires", "Glasswater"]).enumerate() {
        let n = u32::try_from(at).unwrap() + 1;
        let tags = Tags {
            track: Some(n),
            year: Some(2023),
            genre: Some("Ambient".to_owned()),
            ..tags(title, "Halcyon Drive", "Neon Tide")
        };
        lib.add(&format!("{DIR}/{name}"), 440 + 10 * n, 2 + n, &tags);
    }
    lib.add(&format!("{DIR}/{}", FILES[2]), 500, 4, &Tags::default());
    lib.scan().await;
    lib
}

/// Everything an import may change: the album, its tracks with their artists, its genres, the
/// artists and genres of the library, and the records of the import. Each table in the order of its
/// key: rows written again (a restore re-links the tracks) come back in another storage order.
async fn state(lib: &Lib) -> String {
    sqlx::query_scalar(
        "SELECT json_array(
            (SELECT json_group_array(json_array(id, title, sort_title, album_artist_id, year,
                     release_date, label, genre_primary_id, cover_source, cover_ref, cover_hash,
                     dominant_color, deezer_album_id, override_values, track_count) ORDER BY id)
             FROM albums),
            (SELECT json_group_array(json_array(id, title, sort_title, disc_no, track_no,
                     deezer_track_id, override_values, file_tags) ORDER BY id) FROM tracks),
            (SELECT json_group_array(json_array(track_id, artist_id, role, position, name)
                     ORDER BY track_id, artist_id, role) FROM track_artists),
            (SELECT json_group_array(json_array(album_id, genre_id, is_primary)
                     ORDER BY album_id, genre_id) FROM album_genres),
            (SELECT json_group_array(json_array(id, name, album_count, track_count, featured_count,
                     deezer_artist_id, image_ref) ORDER BY id) FROM artists),
            (SELECT json_group_array(json_array(id, name) ORDER BY id) FROM genres),
            (SELECT COUNT(*) FROM deezer_imports), (SELECT COUNT(*) FROM track_matches))",
    )
    .fetch_one(lib.db.read())
    .await
    .unwrap()
}

/// The SHA-256 of each music file.
fn hashes(lib: &Lib) -> Vec<Vec<u8>> {
    FILES
        .iter()
        .map(|name| {
            Sha256::digest(std::fs::read(lib.path(&format!("{DIR}/{name}"))).unwrap()).to_vec()
        })
        .collect()
}

/// The import of "Neon Tide (Deluxe)" by "Halcyon Drive & Co", its first file matched with a track
/// that has a guest, its third (no tags) with another.
async fn import(lib: &Lib, fill: bool) -> Import {
    let album = lib.count("SELECT id FROM albums").await;
    let (first, third) = (
        lib.id(&format!("{DIR}/{}", FILES[0])).await,
        lib.id(&format!("{DIR}/{}", FILES[2])).await,
    );
    let track = |track_id: i64, deezer: i64, title: &str, number: i64, artists: &[&str]| Track {
        track_id,
        deezer_track_id: deezer,
        title: title.to_owned(),
        disc: 1,
        number,
        artists: artists.iter().map(|a| (*a).to_owned()).collect(),
        method: "same_title".to_owned(),
        confidence: 1.0,
    };
    Import {
        album_id: album,
        deezer_album_id: 42,
        title: Some("Neon Tide (Deluxe)".to_owned()),
        artist: Some(Artist {
            name: "Halcyon Drive & Co".to_owned(),
            deezer_id: 7,
            picture: true,
        }),
        release_date: Some("2024-03-15".to_owned()),
        label: Some("Etichetta Sintetica".to_owned()),
        genres: Some(vec!["Elettronica".to_owned(), "Pop".to_owned()]),
        cover: Some(Cover {
            source: "deezer",
            reference: Some("42".to_owned()),
            hash: Some("ab".repeat(32)),
            color: Some("#112233".to_owned()),
        }),
        fill,
        tracks: vec![
            track(
                first,
                100,
                "Signal Fires Pt. 1",
                1,
                &["Halcyon Drive & Co", "Mira Sol"],
            ),
            track(third, 102, "Coastal Static", 3, &["Halcyon Drive & Co"]),
        ],
        user_id: None,
        imported_at: 1_800_000_000,
        mapping: "[]".to_owned(),
    }
}

async fn apply(lib: &Lib, import: &Import) {
    let mut tx = lib.db.begin_write().await.unwrap();
    imports::apply(&mut tx, import).await.unwrap();
    tx.commit().await.unwrap();
}

async fn restore(lib: &Lib, album: i64) {
    let mut tx = lib.db.begin_write().await.unwrap();
    imports::restore(&mut tx, album).await.unwrap();
    tx.commit().await.unwrap();
}

async fn text(lib: &Lib, sql: &'static str) -> String {
    sqlx::query_scalar(sql)
        .fetch_one(lib.db.read())
        .await
        .unwrap()
}

#[tokio::test]
async fn an_import_shows_deezer_and_a_restore_gives_back_the_files() {
    let lib = library().await;
    let (before, files) = (state(&lib).await, hashes(&lib));
    let import = import(&lib, false).await;
    apply(&lib, &import).await;
    assert_eq!(
        text(
            &lib,
            "SELECT json_array(a.title, ar.name, a.year, a.release_date, a.label, a.cover_source,
                           a.cover_ref, a.dominant_color, a.deezer_album_id, ar.album_count,
                           ar.deezer_artist_id, ar.image_ref)
                    FROM albums a JOIN artists ar ON ar.id = a.album_artist_id"
        )
        .await,
        r##"["Neon Tide (Deluxe)","Halcyon Drive & Co",2024,"2024-03-15","Etichetta Sintetica","deezer","42","#112233",42,1,7,"7"]"##
    );
    // The files keep their own artist, not the one the import gave two of the three tracks.
    assert_eq!(
        text(
            &lib,
            "SELECT ar.name FROM albums a
                    JOIN artists ar ON ar.id = json_extract(a.file_values, '$.album_artist_id')"
        )
        .await,
        "Halcyon Drive"
    );
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM albums").await,
        1,
        "the album shows once"
    );
    assert_eq!(
        text(
            &lib,
            "SELECT group_concat(x, ',') FROM (
                        SELECT g.name || ':' || ag.is_primary AS x
                        FROM album_genres ag JOIN genres g ON g.id = ag.genre_id
                        ORDER BY ag.is_primary DESC)"
        )
        .await,
        "Elettronica:1,Pop:0"
    );
    assert_eq!(
        text(
            &lib,
            "SELECT group_concat(x, ',') FROM (
                        SELECT t.title || '/' || t.track_no || '/' || ta.role || ':' || ta.name AS x
                        FROM tracks t JOIN track_artists ta ON ta.track_id = t.id
                        ORDER BY t.track_no, ta.position)"
        )
        .await,
        "Signal Fires Pt. 1/1/primary:Halcyon Drive & Co,Signal Fires Pt. 1/1/featured:Mira Sol,\
         Glasswater/2/primary:Halcyon Drive,Coastal Static/3/primary:Halcyon Drive & Co"
    );
    assert_eq!(lib.count("SELECT COUNT(*) FROM track_matches").await, 2);
    assert_eq!(lib.count("SELECT COUNT(*) FROM deezer_imports").await, 1);
    // A second import replaces the first; a restore brings back what the files gave.
    apply(&lib, &import).await;
    assert_eq!(lib.count("SELECT COUNT(*) FROM track_matches").await, 2);
    restore(&lib, import.album_id).await;
    assert_eq!(state(&lib).await, before);
    assert_eq!(hashes(&lib), files, "the music files are untouched");
}

#[tokio::test]
async fn a_scan_keeps_the_imported_values() {
    let lib = library().await;
    let import = import(&lib, false).await;
    apply(&lib, &import).await;
    let imported = state(&lib).await;
    lib.scan().await;
    assert_eq!(state(&lib).await, imported, "a scan without changes");
    let retagged = Tags {
        track: Some(1),
        ..tags("Signal Fires (Live)", "Someone Else", "Neon Tide")
    };
    lib.retag(&format!("{DIR}/{}", FILES[0]), &retagged);
    lib.scan().await;
    assert_eq!(
        text(
            &lib,
            "SELECT json_array(t.title, ta.name, a.title)
                    FROM tracks t JOIN track_artists ta ON ta.track_id = t.id AND ta.position = 0
                    JOIN albums a ON a.id = t.album_id WHERE t.track_no = 1"
        )
        .await,
        r#"["Signal Fires Pt. 1","Halcyon Drive & Co","Neon Tide (Deluxe)"]"#
    );
    restore(&lib, import.album_id).await;
    assert_eq!(
        text(
            &lib,
            "SELECT json_array(t.title, ta.name)
                    FROM tracks t JOIN track_artists ta ON ta.track_id = t.id AND ta.position = 0
                    WHERE t.track_no = 1"
        )
        .await,
        r#"["Signal Fires (Live)","Someone Else"]"#
    );
}

#[tokio::test]
async fn completing_the_empty_fields_keeps_the_tags() {
    let lib = library().await;
    let mut import = import(&lib, true).await;
    // In "fill" mode the server sends only the fields of the album the files leave empty.
    import.title = None;
    import.artist = None;
    import.genres = None;
    import.release_date = None;
    apply(&lib, &import).await;
    assert_eq!(
        text(
            &lib,
            "SELECT json_array(a.title, ar.name, a.label, a.year)
                    FROM albums a JOIN artists ar ON ar.id = a.album_artist_id"
        )
        .await,
        r#"["Neon Tide","Halcyon Drive","Etichetta Sintetica",2023]"#
    );
    assert_eq!(
        text(
            &lib,
            "SELECT group_concat(x, ',') FROM (
                        SELECT t.title || ':' || ta.name AS x FROM tracks t
                        JOIN track_artists ta ON ta.track_id = t.id AND ta.position = 0
                        ORDER BY t.track_no)"
        )
        .await,
        "Signal Fires:Halcyon Drive,Glasswater:Halcyon Drive,Coastal Static:Halcyon Drive & Co"
    );
}

#[tokio::test]
async fn the_guests_of_the_tags_stay_when_deezer_names_none() {
    const CREDITS: &str = "SELECT group_concat(x, ',') FROM (
            SELECT t.track_no || '/' || ta.role || ':' || ta.name AS x
            FROM tracks t JOIN track_artists ta ON ta.track_id = t.id
            WHERE t.track_no != 2 ORDER BY t.track_no, ta.position)";
    let lib = library().await;
    let retag = |file: usize, track: u32, artist: &str| {
        let tags = Tags {
            track: Some(track),
            ..tags("Title", artist, "Neon Tide")
        };
        lib.retag(&format!("{DIR}/{}", FILES[file]), &tags);
    };
    let retag_all = || {
        retag(0, 1, "Halcyon Drive feat. Ada Nox");
        retag(2, 3, "Halcyon Drive feat. Ada Nox; halcyon drive & co");
    };
    retag_all();
    lib.scan().await;
    let files = text(&lib, CREDITS).await;
    let import = import(&lib, false).await;
    apply(&lib, &import).await;
    // Deezer names a guest of the first track; of the third, only the main artist, a guest in its tags.
    let imported = "1/primary:Halcyon Drive & Co,1/featured:Mira Sol,\
                    3/primary:Halcyon Drive & Co,3/featured:Ada Nox";
    assert_eq!(text(&lib, CREDITS).await, imported);
    retag_all();
    let report = lib.scan().await;
    assert_eq!(report.changed, 2, "the scan reads both files again");
    assert_eq!(text(&lib, CREDITS).await, imported, "a scan keeps them");
    restore(&lib, import.album_id).await;
    assert_eq!(text(&lib, CREDITS).await, files);
}

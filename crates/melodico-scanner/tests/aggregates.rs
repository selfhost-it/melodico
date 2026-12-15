//! Album and artist counts, orphan artists and genres, and a scan without changes that writes
//! nothing.

mod common;

use common::{Lib, tags};
use synthlib::catalog::Tags;

fn track(title: &str, artist: &str, album: &str, disc: u32, genre: &str) -> Tags {
    Tags {
        disc: Some(disc),
        genre: Some(genre.to_owned()),
        ..tags(title, artist, album)
    }
}

/// (`track_count`, `disc_count`, `duration_ms`, `total_size`) of the album of the folder `dir`.
async fn album(lib: &Lib, dir: &str) -> (i64, i64, i64, i64) {
    sqlx::query_as(
        "SELECT a.track_count, a.disc_count, a.duration_ms, a.total_size
         FROM albums a JOIN folders f ON f.id = a.folder_id WHERE f.path = ?",
    )
    .bind(dir)
    .fetch_one(lib.db.read())
    .await
    .unwrap()
}

/// (`album_count`, `track_count`, `featured_count`) of the artist `name`, if it exists.
async fn artist(lib: &Lib, name: &str) -> Option<(i64, i64, i64)> {
    sqlx::query_as("SELECT album_count, track_count, featured_count FROM artists WHERE name = ?")
        .bind(name)
        .fetch_optional(lib.db.read())
        .await
        .unwrap()
}

async fn genre(lib: &Lib, name: &str) -> bool {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM genres WHERE name = ?")
        .bind(name)
        .fetch_one(lib.db.read())
        .await
        .unwrap()
        > 0
}

fn size(lib: &Lib, paths: &[&str]) -> i64 {
    paths
        .iter()
        .map(|p| i64::try_from(std::fs::metadata(lib.path(p)).unwrap().len()).unwrap())
        .sum()
}

#[tokio::test]
async fn albums_and_artists_count_their_present_tracks() {
    let lib = Lib::new().await;
    lib.add(
        "A/CD1/01.flac",
        300,
        1,
        &track("Uno", "Lena Varo", "Neon", 1, "Rock"),
    );
    lib.add(
        "A/CD1/02.flac",
        310,
        1,
        &track("Due", "Lena Varo", "Neon", 1, "Rock"),
    );
    let guests = "Lena Varo feat. Tom Ash; Mia Sol";
    lib.add(
        "A/CD2/01.flac",
        320,
        2,
        &track("Tre", guests, "Neon", 2, "Pop"),
    );
    lib.add(
        "A/CD2/02.flac",
        330,
        1,
        &track("Quattro", "Lena Varo", "Neon", 2, "Rock"),
    );
    lib.add(
        "B/01.flac",
        340,
        1,
        &track("Cinque", "Tom Ash", "Sole", 1, "Jazz"),
    );
    lib.scan().await;
    let (tracks, discs, duration, total) = album(&lib, "A").await;
    assert_eq!((tracks, discs), (4, 2));
    assert!((4_900..=5_100).contains(&duration), "{duration}");
    let files = [
        "A/CD1/01.flac",
        "A/CD1/02.flac",
        "A/CD2/01.flac",
        "A/CD2/02.flac",
    ];
    assert_eq!(total, size(&lib, &files));
    assert_eq!(artist(&lib, "Lena Varo").await, Some((1, 4, 0)));
    assert_eq!(artist(&lib, "Tom Ash").await, Some((1, 1, 1)));
    assert_eq!(artist(&lib, "Mia Sol").await, Some((0, 0, 1)));

    // A missing track keeps its artists and genres, but no longer counts.
    std::fs::remove_file(lib.path("B/01.flac")).unwrap();
    lib.scan().await;
    assert_eq!(album(&lib, "B").await, (0, 0, 0, 0));
    assert_eq!(artist(&lib, "Tom Ash").await, Some((0, 0, 1)));
    assert!(genre(&lib, "Jazz").await);

    // Guests and genres no track gives any more go, unless a user keeps the artist.
    lib.exec("INSERT INTO users (username, display_name) VALUES ('ada', 'Ada')")
        .await;
    lib.exec(
        "INSERT INTO favorites (user_id, kind, ref_id)
         SELECT 1, 'artist', id FROM artists WHERE name = 'Mia Sol'",
    )
    .await;
    lib.retag(
        "A/CD2/01.flac",
        &track("Tre", "Lena Varo", "Neon", 2, "Rock"),
    );
    lib.scan().await;
    assert_eq!(artist(&lib, "Mia Sol").await, Some((0, 0, 0)));
    assert_eq!(artist(&lib, "Tom Ash").await, Some((0, 0, 0)));
    assert!(!genre(&lib, "Pop").await);

    // The purge of the missing track takes its artist and genre with it.
    lib.exec("INSERT INTO settings (key, value) VALUES ('scan.missing_days', '0')")
        .await;
    lib.scan().await;
    assert_eq!(artist(&lib, "Tom Ash").await, None);
    assert!(!genre(&lib, "Jazz").await);
    assert_eq!(artist(&lib, "Mia Sol").await, Some((0, 0, 0)));
}

#[tokio::test]
async fn the_artist_of_an_album_counts_its_tracks_by_other_artists() {
    let lib = Lib::new().await;
    for (file, title, artist) in [
        ("C/01.flac", "Sabbia", "Miro Sol"),
        ("C/02.flac", "Onda", "Ada Neri"),
    ] {
        let tags = Tags {
            album_artist: Some("DJ Cometa".to_owned()),
            ..track(title, artist, "Estate", 1, "Dance")
        };
        lib.add(file, 300, 1, &tags);
    }
    lib.scan().await;
    assert_eq!(artist(&lib, "DJ Cometa").await, Some((1, 2, 0)));
    assert_eq!(artist(&lib, "Miro Sol").await, Some((0, 1, 0)));
}

#[tokio::test]
async fn a_second_scan_without_changes_writes_nothing() {
    let lib = Lib::new().await;
    synthlib::edge::build(&lib.root).unwrap();
    lib.scan().await;
    let changes = || async {
        sqlx::query_scalar::<_, i64>("SELECT total_changes()")
            .fetch_one(lib.db.write())
            .await
            .unwrap()
    };
    let before = changes().await;
    lib.scan().await;
    assert_eq!(changes().await, before);
}

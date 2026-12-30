//! Album and artist counts, orphan artists and genres, and a scan without changes that writes
//! nothing.

mod common;

use common::{Lib, tags};
use melodico_core::library::genres;
use melodico_core::playlists::{self, smart};
use serde_json::json;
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

/// A smart playlist of Ada with the tracks whose `field` is `id`.
async fn playlist(lib: &Lib, field: &str, id: i64, multiple: bool) -> i64 {
    let value = if multiple {
        json!([999, id])
    } else {
        json!(id)
    };
    let rules = json!([{ "field": field, "op": "is", "value": value }]);
    let rules = json!({ "v": 1, "match": "all", "rules": rules, "order": "title" });
    let rules = serde_json::from_value(rules).unwrap();
    smart::create(&lib.db, 1, field, "", &rules).await.unwrap()
}

/// The tracks of the smart playlist `id` now, and the names in its rules.
async fn found(lib: &Lib, id: i64) -> (i64, Vec<String>) {
    let page = playlists::show(&lib.db, 1, id).await.unwrap();
    let names = page.rule_genres.into_iter().chain(page.rule_artists);
    (page.summary.track_count, names.map(|n| n.name).collect())
}

#[tokio::test]
async fn a_smart_playlist_stays_on_its_genre_and_artist_when_they_lose_their_tracks() {
    for multiple in [false, true] {
        referenced_names_survive_purge(multiple).await;
    }
}

async fn referenced_names_survive_purge(multiple: bool) {
    let lib = Lib::new().await;
    lib.exec("INSERT INTO settings (key, value) VALUES ('scan.missing_days', '0')")
        .await;
    lib.exec("INSERT INTO users (username, display_name) VALUES ('ada', 'Ada')")
        .await;
    for (file, tone) in [("A/01.flac", 300), ("A/02.flac", 310), ("A/03.flac", 320)] {
        lib.add(file, tone, 1, &track(file, "Lena Varo", "Neon", 1, "Rock"));
    }
    lib.scan().await;
    // The last genre: without AUTOINCREMENT, SQLite gives its id again once it is deleted.
    let jazz = track("Cinque", "Tom Ash", "Sole", 1, "Jazz");
    lib.add("B/01.flac", 340, 1, &jazz);
    lib.scan().await;
    let genre_id = "SELECT id FROM genres WHERE name = 'Jazz'";
    let by_genre = playlist(&lib, "genre", lib.count(genre_id).await, multiple).await;
    let artist_id = "SELECT id FROM artists WHERE name = 'Tom Ash'";
    let by_artist = playlist(&lib, "artist", lib.count(artist_id).await, multiple).await;
    let (jazz_name, tom_name) = (vec!["Jazz".to_owned()], vec!["Tom Ash".to_owned()]);
    assert_eq!(found(&lib, by_genre).await, (1, jazz_name.clone()));

    // The purge deletes the only track of both, then a new genre and a new artist come.
    std::fs::remove_file(lib.path("B/01.flac")).unwrap();
    lib.scan().await;
    assert_eq!(lib.count("SELECT count(*) FROM tracks").await, 3);
    let folk = track("Sei", "Mia Sol", "Luna", 1, "Folk");
    lib.add("C/01.flac", 360, 1, &folk);
    lib.scan().await;
    assert_eq!(found(&lib, by_genre).await, (0, jazz_name.clone()));
    assert_eq!(found(&lib, by_artist).await, (0, tom_name.clone()));
    let listed = genres::list(&lib.db).await.unwrap();
    let listed: Vec<_> = listed.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(listed, ["Folk", "Rock"], "the lists show no empty genre");

    lib.add("B/01.flac", 340, 1, &jazz);
    lib.scan().await;
    assert_eq!(found(&lib, by_genre).await, (1, jazz_name));
    assert_eq!(found(&lib, by_artist).await, (1, tom_name));

    // Without the rules they go, as before.
    for id in [by_genre, by_artist] {
        playlists::delete(&lib.db, 1, id).await.unwrap();
    }
    std::fs::remove_file(lib.path("B/01.flac")).unwrap();
    lib.scan().await;
    assert!(!genre(&lib, "Jazz").await);
    assert_eq!(artist(&lib, "Tom Ash").await, None);
}

#[tokio::test]
async fn the_artist_of_an_album_counts_its_tracks_by_other_artists() {
    let lib = Lib::new().await;
    for (file, title, artist) in [
        ("C/01.flac", "Sabbia", "Miro Sol"),
        ("C/02.flac", "Onda", "Ada Neri"),
        ("C/03.flac", "Riva", "DJ Cometa"),
        ("C/04.flac", "Luce", "Ada Neri"),
        ("C/05.flac", "Vento", "Ada Neri"),
    ] {
        let tags = Tags {
            album_artist: Some("DJ Cometa".to_owned()),
            ..track(title, artist, "Estate", 1, "Dance")
        };
        lib.add(file, 300, 1, &tags);
    }
    lib.scan().await;
    // The third track belongs to both sets of credits.
    assert_eq!(artist(&lib, "DJ Cometa").await, Some((1, 5, 0)));
    assert_eq!(artist(&lib, "Miro Sol").await, Some((0, 1, 0)));
    std::fs::remove_file(lib.path("C/01.flac")).unwrap();
    lib.scan().await;
    assert_eq!(artist(&lib, "DJ Cometa").await, Some((1, 4, 0)));
    assert_eq!(artist(&lib, "Miro Sol").await, Some((0, 0, 0)));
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

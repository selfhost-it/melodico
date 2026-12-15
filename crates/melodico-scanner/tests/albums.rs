//! Albums of nested and disc folders.

mod common;

use common::{Lib, tags};

/// (album folder, tracks) of every album, by folder.
async fn albums(lib: &Lib) -> Vec<(String, i64)> {
    sqlx::query_as(
        "SELECT f.path, COUNT(t.id) FROM albums a
         JOIN folders f ON f.id = a.folder_id
         JOIN tracks t ON t.album_id = a.id
         GROUP BY a.id ORDER BY f.path",
    )
    .fetch_all(lib.db.read())
    .await
    .unwrap()
}

#[tokio::test]
async fn nested_folders_are_albums_and_disc_folders_join_their_parent() {
    let lib = Lib::new().await;
    lib.add("A/01.flac", 300, 1, &tags("Uno", "X", "Singoli"));
    lib.add("A/Album/01.flac", 310, 1, &tags("Due", "X", "Album"));
    lib.add("A/Album/CD2/01.flac", 320, 1, &tags("Tre", "X", "Album"));
    lib.add(
        "A/Album/Bonus/01.flac",
        330,
        1,
        &tags("Quattro", "X", "Extra"),
    );
    lib.scan().await;
    assert_eq!(
        albums(&lib).await,
        [
            ("A".to_owned(), 1),
            ("A/Album".to_owned(), 2),
            ("A/Album/Bonus".to_owned(), 1)
        ]
    );
    let disc: Option<i64> =
        sqlx::query_scalar("SELECT disc_no FROM tracks WHERE path = 'A/Album/CD2/01.flac'")
            .fetch_one(lib.db.read())
            .await
            .unwrap();
    assert_eq!(disc, Some(2));
}

#[tokio::test]
async fn an_album_of_disc_folders_moves_whole() {
    let lib = Lib::new().await;
    lib.add("X/CD1/01.flac", 300, 1, &tags("Uno", "X", "Album"));
    lib.add("X/CD2/01.flac", 310, 1, &tags("Due", "X", "Album"));
    lib.scan().await;
    let album: i64 = lib.count("SELECT id FROM albums").await;
    lib.rename("X/CD1/01.flac", "Y/CD1/01.flac");
    lib.rename("X/CD2/01.flac", "Y/CD2/01.flac");
    lib.scan().await;
    assert_eq!(albums(&lib).await, [("Y".to_owned(), 2)]);
    assert_eq!(lib.count("SELECT id FROM albums").await, album);
}

#[tokio::test]
async fn the_title_is_the_most_frequent_album_tag() {
    let lib = Lib::new().await;
    lib.add(
        "2020 – Cartella/01.flac",
        300,
        1,
        &tags("Uno", "X", "Titolo"),
    );
    lib.add(
        "2020 – Cartella/02.flac",
        310,
        1,
        &tags("Due", "X", "Altro"),
    );
    lib.add(
        "2020 – Cartella/03.flac",
        320,
        1,
        &tags("Tre", "X", "Altro"),
    );
    lib.scan().await;
    let title: String = sqlx::query_scalar("SELECT title FROM albums")
        .fetch_one(lib.db.read())
        .await
        .unwrap();
    assert_eq!(title, "Altro");
}

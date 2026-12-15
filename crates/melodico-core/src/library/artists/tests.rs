use super::*;
use crate::db::testing::{LIBRARY, USER_DATA, temp_db};

/// `LIBRARY` and `USER_DATA` with the counts of the scan: "Guest" is only a guest.
const COUNTS: &str = r"
UPDATE albums SET track_count = 2, disc_count = 1 WHERE id = 1;
UPDATE artists SET album_count = 1, track_count = 2 WHERE id = 1;
UPDATE artists SET featured_count = 1 WHERE id = 2;
";

async fn library() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    for sql in [LIBRARY, USER_DATA, COUNTS] {
        sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
    }
    (dir, db)
}

#[tokio::test]
async fn only_main_artists_are_listed_with_the_plays_of_the_user() {
    let (_dir, db) = library().await;
    let page = list(&db, 1, &ArtistQuery::default()).await.unwrap();
    assert_eq!(page.total, 1);
    let artist = &page.items[0];
    assert_eq!(
        (artist.name.as_str(), artist.genre.as_deref()),
        ("Artist", Some("Jazz"))
    );
    assert_eq!((artist.plays, artist.last_played_at), (4, Some(300)));
    let soul = ArtistQuery {
        genre: Some(2),
        ..ArtistQuery::default()
    };
    assert_eq!(list(&db, 1, &soul).await.unwrap().total, 1);
    let none = ArtistQuery {
        genre: Some(99),
        ..ArtistQuery::default()
    };
    assert_eq!(list(&db, 1, &none).await.unwrap().total, 0);
}

#[tokio::test]
async fn a_guest_has_a_page_with_its_collaborations() {
    let (_dir, db) = library().await;
    let guest = artist(&db, 1, 2).await.unwrap();
    assert_eq!(guest.artist.album_count, 0);
    assert_eq!((guest.featured_count, guest.rating), (1, Some(3)));
    let ids: Vec<i64> = guest.collaborations.iter().map(|t| t.id).collect();
    assert_eq!(ids, [1]);
    assert_eq!(guest.albums.len(), 0);
    assert_eq!(
        guest.top_tracks.len(),
        1,
        "plays of the tracks where it is a guest count"
    );
    let main = artist(&db, 1, 1).await.unwrap();
    let ids: Vec<i64> = main.collaborations.iter().map(|t| t.id).collect();
    assert_eq!(ids, [1], "its own track with a guest");
    assert_eq!(main.albums.len(), 1);
    assert_eq!(main.duration_ms, 0, "the tracks of LIBRARY have no length");
    assert_eq!(
        main.top_tracks.iter().map(|t| t.id).collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(matches!(artist(&db, 1, 99).await, Err(Error::NotFound)));
}

#[tokio::test]
async fn the_same_genre_is_the_genre_of_the_artist_card() {
    let (_dir, db) = library().await;
    // "Jazzman" is Jazz like "Artist"; "Soulman" is Soul, with Jazz only on some tracks.
    let sql = r#"
        INSERT INTO folders (id, path, parent_id, name, mtime) VALUES
            (3, 'Blue', NULL, 'Blue', 0), (4, 'Deep', NULL, 'Deep', 0);
        INSERT INTO artists (id, name, sort_name, name_norm, album_count, track_count) VALUES
            (3, 'Jazzman', 'Jazzman', 'jazzman', 1, 1), (4, 'Soulman', 'Soulman', 'soulman', 1, 1);
        INSERT INTO albums (id, folder_id, title, sort_title, album_artist_id, genre_primary_id,
                            file_values, track_count) VALUES
            (2, 3, 'Blue', 'Blue', 3, 1, '{"title":"Blue"}', 1),
            (3, 4, 'Deep', 'Deep', 4, 2, '{"title":"Deep"}', 1);
        INSERT INTO album_genres (album_id, genre_id, is_primary) VALUES (2, 1, 1), (3, 2, 1), (3, 1, 0);
    "#;
    sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
    let page = artist(&db, 1, 1).await.unwrap();
    assert_eq!(page.artist.genre.as_deref(), Some("Jazz"));
    let names: Vec<&str> = page.similar.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Jazzman"]);
    assert_eq!(page.similar_count, 1);
    let guest = artist(&db, 1, 2).await.unwrap();
    assert_eq!((guest.similar.len(), guest.similar_count), (0, 0));
}

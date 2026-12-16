use super::{Album, Artist, Found, Playlist, Track, find};
use crate::db::Db;
use crate::db::testing::{LIBRARY, USER_DATA, temp_db};
use crate::search::{Kind, sync};

/// `LIBRARY` and `USER_DATA` with counts, five more tracks on the album and plays of Anna (1):
/// "Love" (13) twice, "Lovers" (14) once. Bruno (2) played none of them.
const MORE: &str = "
UPDATE albums SET track_count = 7, cover_hash = 'c0ffee' WHERE id = 1;
UPDATE artists SET album_count = 1, track_count = 7 WHERE id = 1;
UPDATE artists SET featured_count = 1 WHERE id = 2;
INSERT INTO artists (id, name, sort_name, name_norm) VALUES (3, 'Beyoncé', 'beyoncé', 'beyoncé');
INSERT INTO folders (id, path, parent_id, name, mtime) VALUES (3, 'Artist/Albatross', 1, 'Albatross', 0);
INSERT INTO albums (id, folder_id, title, sort_title) VALUES (2, 3, 'Albatross', 'albatross');
INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint, title, sort_title,
                    codec, container, is_lossless, is_hires, duration_ms) VALUES
    (10, 1, 2, 'Artist/Album/10.flac', 1, 0, 'f10', 'Glove', 'glove', 'flac', 'flac', 1, 0, 1000),
    (11, 1, 2, 'Artist/Album/11.flac', 1, 0, 'f11', 'Lovely', 'lovely', 'flac', 'flac', 1, 0, 1000),
    (12, 1, 2, 'Artist/Album/12.flac', 1, 0, 'f12', 'Love', 'love', 'flac', 'flac', 1, 0, 1000),
    (13, 1, 2, 'Artist/Album/13.flac', 1, 0, 'f13', 'Love', 'love', 'flac', 'flac', 1, 0, 2000),
    (14, 1, 2, 'Artist/Album/14.flac', 1, 0, 'f14', 'Lovers', 'lovers', 'flac', 'flac', 1, 0, 1000);
INSERT INTO track_artists (track_id, artist_id, role, position) VALUES (13, 1, 'primary', 0);
INSERT INTO plays (user_id, track_id, played_at, source) VALUES
    (1, 13, 1, 'web'), (1, 13, 2, 'web'), (1, 14, 3, 'web');
";

async fn library() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    for sql in [LIBRARY, USER_DATA, MORE] {
        sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
    }
    let mut tx = db.begin_write().await.unwrap();
    sync(&mut tx).await.unwrap();
    tx.commit().await.unwrap();
    (dir, db)
}

async fn track_ids(db: &Db, user: i64, query: &str, limit: i64) -> Vec<i64> {
    let found = find(db, user, query, &[Kind::Track], limit).await.unwrap();
    found.tracks.iter().map(|t| t.id).collect()
}

#[tokio::test]
async fn an_exact_match_comes_first_then_a_prefix_then_a_substring_then_the_plays() {
    let (_dir, db) = library().await;
    assert_eq!(track_ids(&db, 1, "love", 10).await, [13, 12, 14, 11, 10]);
    // Without plays, the title, then the id.
    assert_eq!(track_ids(&db, 2, "LOVE", 10).await, [12, 13, 11, 14, 10]);
    assert_eq!(track_ids(&db, 1, "love", 2).await, [13, 12]);
    // One or two characters: prefixes only.
    assert_eq!(track_ids(&db, 1, "lo", 10).await, [13, 14, 12, 11]);
    assert_eq!(track_ids(&db, 1, "gl", 10).await, [10]);
}

#[tokio::test]
async fn each_kind_has_its_list_with_what_the_palette_shows() {
    let (_dir, db) = library().await;
    let found = find(&db, 1, "al", &Kind::ALL, 10).await.unwrap();
    // "Albatross" has no present track.
    let album = Album {
        id: 1,
        title: "Album".into(),
        artist_id: Some(1),
        artist: Some("Artist".into()),
        year: None,
        cover_hash: Some("c0ffee".into()),
    };
    assert_eq!(
        found,
        Found {
            albums: vec![album],
            ..Found::default()
        }
    );
    let found = find(&db, 1, "Love", &[Kind::Track, Kind::Artist], 1)
        .await
        .unwrap();
    let track = Track {
        id: 13,
        title: "Love".into(),
        artist: Some("Artist".into()),
        album_id: 1,
        album: "Album".into(),
        duration_ms: 2000,
        cover_hash: Some("c0ffee".into()),
    };
    assert_eq!(
        found,
        Found {
            tracks: vec![track],
            ..Found::default()
        }
    );
    let found = find(&db, 1, "ist", &[Kind::Artist], 10).await.unwrap();
    let artist = Artist {
        id: 1,
        name: "Artist".into(),
        album_count: 1,
        image: None,
    };
    assert_eq!(found.artists, [artist]);
    // An artist with a picture gives its version, as the list of the artists does.
    sqlx::raw_sql("UPDATE artists SET image_ref = 'abc' WHERE id = 1")
        .execute(db.write())
        .await
        .unwrap();
    let found = find(&db, 1, "ist", &[Kind::Artist], 10).await.unwrap();
    assert_eq!(found.artists[0].image.as_deref(), Some("abc"));
    let guest = find(&db, 1, "gue", &Kind::ALL, 10).await.unwrap();
    assert_eq!(guest.artists.len(), 1, "a guest has a page too");
}

#[tokio::test]
async fn a_track_shows_its_first_main_artist() {
    let (_dir, db) = library().await;
    // "Artist" (1) has the lower id but comes second.
    sqlx::raw_sql(
        "UPDATE track_artists SET position = 1 WHERE track_id = 13;
         INSERT INTO track_artists (track_id, artist_id, role, position) VALUES (13, 3, 'primary', 0);",
    )
    .execute(db.write())
    .await
    .unwrap();
    let found = find(&db, 1, "love", &[Kind::Track], 1).await.unwrap();
    assert_eq!(found.tracks[0].id, 13);
    assert_eq!(found.tracks[0].artist.as_deref(), Some("Beyoncé"));
}

#[tokio::test]
async fn hidden_items_are_not_found() {
    let (_dir, db) = library().await;
    // "Beyoncé" has no present track: an artist kept for its ratings, say.
    let found = find(&db, 1, "beyonce", &Kind::ALL, 10).await.unwrap();
    assert_eq!(found, Found::default());
    sqlx::query("UPDATE tracks SET missing_since = 1 WHERE id = 13")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(track_ids(&db, 1, "love", 10).await, [12, 14, 11, 10]);
    assert_eq!(
        find(&db, 1, "", &Kind::ALL, 10).await.unwrap(),
        Found::default()
    );
    assert_eq!(
        find(&db, 1, "love", &[], 10).await.unwrap(),
        Found::default()
    );
}

#[tokio::test]
async fn a_user_finds_their_playlists_and_the_shared_ones() {
    let (_dir, db) = library().await;
    let mine = crate::playlists::create(&db, 1, "Lovesongs", "")
        .await
        .unwrap();
    let private = crate::playlists::create(&db, 2, "Love private", "")
        .await
        .unwrap();
    let shared = crate::playlists::create(&db, 2, "Lové shared", "")
        .await
        .unwrap();
    let share = crate::playlists::Edit {
        shared: Some(true),
        ..crate::playlists::Edit::default()
    };
    crate::playlists::update(&db, 2, shared, &share)
        .await
        .unwrap();
    let found = |user: i64, query: &'static str| {
        let db = db.clone();
        async move {
            let found = find(&db, user, query, &[Kind::Playlist], 10).await.unwrap();
            found.playlists.iter().map(|p| p.id).collect::<Vec<_>>()
        }
    };
    // Two prefixes: by name.
    assert_eq!(found(1, "love").await, [mine, shared]);
    assert_eq!(found(1, "lo").await, [mine, shared], "folded at once");
    assert_eq!(found(2, "love").await, [private, shared]);
    let rename = crate::playlists::Edit {
        name: Some("Ballads".into()),
        ..crate::playlists::Edit::default()
    };
    crate::playlists::update(&db, 1, mine, &rename)
        .await
        .unwrap();
    assert_eq!(found(1, "ba").await, [mine]);
    crate::playlists::delete(&db, 2, shared).await.unwrap();
    assert_eq!(found(1, "love").await, Vec::<i64>::new());
    let first = find(&db, 1, "ballads", &[Kind::Playlist], 10)
        .await
        .unwrap();
    assert_eq!(
        first.playlists,
        [Playlist {
            id: mine,
            name: "Ballads".into(),
            cover_hash: None
        }]
    );
}

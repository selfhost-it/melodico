use super::*;
use crate::db::Db;
use crate::db::testing::{LIBRARY, USER_DATA, temp_db};

async fn library() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    for sql in [
        LIBRARY,
        USER_DATA,
        "UPDATE albums SET track_count = 2, year = 1999, added_at = 0;
         UPDATE artists SET album_count = 1, track_count = 2 WHERE id = 1;
         UPDATE artists SET featured_count = 1 WHERE id = 2;
         UPDATE tracks SET added_at = 86400, channels = 2;
         UPDATE favorites SET created_at = 60;",
    ] {
        sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
    }
    (dir, db)
}

#[tokio::test]
async fn songs_keep_the_order_of_their_ids_and_the_data_of_the_user() {
    let (_dir, db) = library().await;
    let found = songs(&db, 1, &[2, 99, 1]).await.unwrap();
    let ids: Vec<i64> = found.iter().map(|s| s.id).collect();
    assert_eq!(ids, [2, 1], "an unknown id is left out");
    let one = &found[1];
    assert_eq!(one.rating, Some(5));
    assert_eq!(one.plays, 3);
    assert_eq!(one.played.as_deref(), Some("1970-01-01T00:05:00Z"));
    assert_eq!(one.created, "1970-01-02T00:00:00Z");
    assert_eq!(one.album_artist.as_deref(), Some("Artist"));
    assert_eq!(one.year, Some(1999), "the year of the album");
    let names =
        |list: &[crate::library::Named]| list.iter().map(|n| n.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&one.artists), ["Artist"]);
    assert_eq!(names(&one.guests), ["Guest"]);
    assert_eq!(names(&one.genres), ["Jazz", "Soul"]);
    assert_eq!(found[0].starred.as_deref(), Some("1970-01-01T00:01:00Z"));
    let other = songs(&db, 2, &[1]).await.unwrap();
    assert_eq!((other[0].rating, other[0].plays), (Some(2), 1));

    sqlx::query("UPDATE tracks SET missing_since = 1 WHERE id = 2")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(songs(&db, 1, &[2]).await.unwrap(), []);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn song_batches_share_one_snapshot_and_one_reader() {
    let (_dir, db) = library().await;
    // Leave one reader. A second acquisition for the credits would stall.
    let mut busy = Vec::new();
    for _ in 1..db.read().options().get_max_connections() {
        busy.push(db.read().acquire().await.unwrap());
    }
    let mut ids = vec![99; 511];
    ids.extend([1, 2]);
    let mut seen = Vec::new();
    let mut batches = 0;
    let read = song_batches(&db, 1, &ids, |songs| {
        seen.extend(songs.into_iter().map(|s| s.id));
        batches += 1;
        if batches == 1 {
            assert_eq!(seen, [1]);
            // A scan marks both songs missing before the second batch starts.
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current()
                    .block_on(
                        sqlx::query("UPDATE tracks SET missing_since = 1").execute(db.write()),
                    )
                    .unwrap();
            });
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), read)
        .await
        .expect("one reader should suffice")
        .unwrap();
    assert_eq!(batches, 2);
    assert_eq!(seen, [1, 2]);
    assert_eq!(songs(&db, 1, &[1, 2]).await.unwrap(), []);
}

#[tokio::test]
async fn albums_and_artists_have_the_data_of_the_user() {
    let (_dir, db) = library().await;
    let album = &albums(&db, 1, &[1]).await.unwrap()[0];
    assert_eq!(album.genres, ["Jazz", "Soul"]);
    assert_eq!(album.genre.as_deref(), Some("Jazz"));
    assert_eq!((album.rating, album.plays, album.songs), (Some(4), 4, 2));
    assert_eq!(album.played.as_deref(), Some("1970-01-01T00:05:00Z"));
    assert!(album.starred.is_some());
    assert_eq!(albums(&db, 2, &[1]).await.unwrap()[0].plays, 1);

    let found = artists(&db, 1, &[2, 1]).await.unwrap();
    let names: Vec<&str> = found.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Guest", "Artist"]);
    assert_eq!((found[0].rating, found[0].albums), (Some(3), 0));
    assert!(artists(&db, 2, &[1]).await.unwrap()[0].starred.is_some());
    assert_eq!(
        main_artist_ids(&db).await.unwrap(),
        [1],
        "guests are not main artists"
    );
}

#[tokio::test]
async fn an_album_lists_its_songs_and_an_artist_its_albums() {
    let (_dir, db) = library().await;
    assert_eq!(album_song_ids(&db, 1).await.unwrap(), [1, 2]);
    assert_eq!(artist_album_ids(&db, 1).await.unwrap(), [1]);
    assert_eq!(artist_album_ids(&db, 2).await.unwrap(), Vec::<i64>::new());
    assert!(last_modified(&db).await.unwrap() > 0);
}

#[tokio::test]
async fn the_end_of_a_scan_is_a_change_of_the_library() {
    let (_dir, db) = library().await;
    let before = last_modified(&db).await.unwrap();
    // A scan that only marks tracks missing writes no album and no artist.
    let ended = before / 1000 + 60;
    sqlx::query("INSERT INTO jobs (kind, state, finished_at, triggered_by) VALUES ('scan', 'done', ?, 'user')")
        .bind(ended)
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(last_modified(&db).await.unwrap(), ended * 1000);
}

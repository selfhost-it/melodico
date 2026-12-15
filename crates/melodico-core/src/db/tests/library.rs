//! The library tables, migration `0003_library`.

use sqlx::{AssertSqlSafe, SqlitePool};

use crate::db::testing::{LIBRARY, temp_db};

/// Asserts that `sql` reads every table through an index and needs no temporary sort.
pub(super) async fn assert_indexed(pool: &SqlitePool, sql: &str) {
    let plan: Vec<(i64, i64, i64, String)> =
        sqlx::query_as(AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
            .fetch_all(pool)
            .await
            .unwrap();
    let steps: Vec<String> = plan.into_iter().map(|step| step.3).collect();
    for step in &steps {
        assert!(
            step.contains("INDEX") || step.contains("PRIMARY KEY"),
            "{sql}: {steps:?}"
        );
    }
}

#[tokio::test]
async fn the_library_tables_hold_an_album() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    for sql in [
        // Paths, normalized names and the album of a folder are unique.
        "INSERT INTO folders (path, name, mtime) VALUES ('Artist', 'Artist', 0)",
        "UPDATE tracks SET path = 'Artist/Album/01.flac' WHERE id = 2",
        "INSERT INTO artists (name, sort_name, name_norm) VALUES ('ARTIST', 'ARTIST', 'artist')",
        "INSERT INTO genres (name, name_norm) VALUES ('JAZZ', 'jazz')",
        "INSERT INTO albums (folder_id, title, sort_title) VALUES (2, 'Again', 'Again')",
        // Closed values and JSON.
        "UPDATE albums SET cover_source = 'web'",
        "UPDATE albums SET override_values = '{'",
        "UPDATE tracks SET file_tags = 'title'",
        "UPDATE tracks SET is_lossless = 2",
        "INSERT INTO track_artists (track_id, artist_id, role, position) VALUES (2, 2, 'guest', 1)",
        // References: a folder with its album cannot go, a track needs its album.
        "DELETE FROM folders WHERE id = 2",
        "UPDATE tracks SET album_id = 99",
    ] {
        let result = sqlx::query(sql).execute(db.write()).await;
        assert!(result.is_err(), "{sql} was accepted");
    }
    sqlx::query("DELETE FROM tracks WHERE id = 1")
        .execute(db.write())
        .await
        .unwrap();
    let links: i64 = sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM track_artists WHERE track_id = 1)
              + (SELECT COUNT(*) FROM track_genres WHERE track_id = 1)",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(
        links, 0,
        "the artists and genres of a deleted track go with it"
    );
}

#[tokio::test]
async fn the_id_of_a_deleted_track_album_or_artist_is_never_reused() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::raw_sql(
        "DELETE FROM tracks;
         DELETE FROM albums;
         DELETE FROM artists WHERE id = 2;
         INSERT INTO artists (name, sort_name, name_norm) VALUES ('New', 'New', 'new');
         INSERT INTO albums (folder_id, title, sort_title) VALUES (2, 'New', 'New');
         INSERT INTO tracks (album_id, folder_id, path, file_size, file_mtime, fingerprint, title,
                             sort_title, codec, container, is_lossless, is_hires)
             SELECT id, 2, 'Artist/Album/03.flac', 1, 0, 'fp3', 'New', 'New', 'flac', 'flac', 1, 0
             FROM albums;",
    )
    .execute(db.write())
    .await
    .unwrap();
    let ids: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT max(id) FROM artists), (SELECT max(id) FROM albums), (SELECT max(id) FROM tracks)",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(
        ids,
        (3, 2, 3),
        "a new row gets a new id, never the one of a deleted row"
    );
}

#[tokio::test]
async fn the_queries_of_the_pages_use_indexes() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    for sql in [
        "SELECT id FROM albums WHERE album_artist_id = 1 ORDER BY sort_title",
        "SELECT id FROM albums ORDER BY sort_title LIMIT 50",
        "SELECT id FROM albums ORDER BY added_at DESC LIMIT 50",
        "SELECT id FROM albums WHERE genre_primary_id = 1",
        "SELECT album_id FROM album_genres WHERE genre_id = 1",
        "SELECT id FROM artists ORDER BY sort_name LIMIT 50",
        "SELECT id FROM tracks WHERE album_id = 1 ORDER BY disc_no, track_no",
        "SELECT id FROM tracks ORDER BY added_at DESC LIMIT 50",
        "SELECT track_id FROM track_genres WHERE genre_id = 1",
        "SELECT track_id FROM track_artists WHERE artist_id = 2 AND role = 'featured'",
        "SELECT id FROM tracks WHERE missing_since < 1700000000",
        "SELECT id FROM tracks WHERE fingerprint = 'fp1'",
        "SELECT id FROM folders WHERE parent_id = 1",
    ] {
        assert_indexed(db.read(), sql).await;
    }
}

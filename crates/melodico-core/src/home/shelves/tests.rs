use tempfile::TempDir;

use super::*;
use crate::db::testing::{LIBRARY, temp_db};

/// `LIBRARY` with its counts, user 1, and a second album of one track added later.
async fn library() -> (TempDir, Db) {
    let (dir, db) = temp_db().await;
    for sql in [
        LIBRARY,
        "INSERT INTO users (id, username, display_name) VALUES (1, 'anna', 'Anna');
         UPDATE albums SET track_count = 2, added_at = 100, year = 2025, format_summary = 'mixed', dominant_color = '#ffffff';
         INSERT INTO folders (id, path, parent_id, name, mtime) VALUES (3, 'Artist/Single', 1, 'Single', 0);
         INSERT INTO albums (id, folder_id, title, sort_title, album_artist_id, track_count, added_at)
             VALUES (2, 3, 'Single', 'Single', 1, 1, 200);
         INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint, track_no,
                             title, sort_title, codec, container, is_lossless, is_hires)
             VALUES (3, 2, 3, 'Artist/Single/01.flac', 1000, 0, 'fp3', 1, 'Three', 'Three', 'flac',
                     'flac', 1, 0);",
    ] {
        sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
    }
    (dir, db)
}

#[tokio::test]
async fn the_albums_added_last_come_first() {
    let (_dir, db) = library().await;
    assert_eq!(added(&db, 5, 0).await.unwrap(), [2, 1]);
    assert_eq!(added(&db, 1, 0).await.unwrap(), [2]);
    let found = albums(&db, &[1, 2, 99]).await.unwrap();
    assert_eq!(found.len(), 2);
    let album = &found[&1];
    assert_eq!(
        (
            album.title.as_str(),
            album.artist.as_deref(),
            album.track_count,
            album.added_at
        ),
        ("Album", Some("Artist"), 2, 100)
    );
    assert_eq!(album.genre.as_deref(), Some("Jazz"));
    assert_eq!(album.year, Some(2025));
    assert_eq!(album.format.as_deref(), Some("mixed"));
    assert_eq!(album.dominant_color.as_deref(), Some("#ffffff"));
    assert_eq!(album.ambient_color.as_deref(), Some("#6b6b6b"));
    assert_eq!(found[&2].ambient_color, None);
}

#[tokio::test]
async fn the_new_albums_are_those_of_the_last_scan_that_ended_well() {
    let (_dir, db) = library().await;
    assert_eq!(welcome(&db).await.unwrap().new_albums, 0, "no scan yet");
    sqlx::raw_sql(
        "INSERT INTO jobs (kind, state, started_at, triggered_by) VALUES
             ('scan', 'done', 150, 'schedule'),
             ('scan', 'failed', 50, 'schedule'),
             ('backup', 'done', 10, 'schedule');",
    )
    .execute(db.write())
    .await
    .unwrap();
    assert_eq!(welcome(&db).await.unwrap().new_albums, 1);
}

#[tokio::test]
async fn the_recent_shelf_stops_at_thirty_days() {
    let (_dir, db) = library().await;
    sqlx::raw_sql("UPDATE albums SET added_at = (id * 2 - 1) * 86400")
        .execute(db.write())
        .await
        .unwrap();
    let since = (32 - super::super::ADDED_DAYS) * 86_400;
    assert_eq!(added(&db, 5, since).await.unwrap(), [2]);
}

#[tokio::test]
async fn library_totals_count_only_present_music_and_round_lossless_share() {
    let (_dir, db) = library().await;
    sqlx::raw_sql("UPDATE tracks SET duration_ms = 1000, is_lossless = id != 3")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(
        totals(&db).await.unwrap(),
        LibraryTotals {
            albums: 2,
            tracks: 3,
            duration_ms: 3000,
            lossless_percent: 67,
        }
    );
    sqlx::raw_sql(
        "UPDATE tracks SET missing_since = 1 WHERE id = 3;
                   UPDATE albums SET track_count = 0 WHERE id = 2",
    )
    .execute(db.write())
    .await
    .unwrap();
    assert_eq!(
        totals(&db).await.unwrap(),
        LibraryTotals {
            albums: 1,
            tracks: 2,
            duration_ms: 2000,
            lossless_percent: 100,
        }
    );
    let (_empty, db) = temp_db().await;
    assert_eq!(totals(&db).await.unwrap(), LibraryTotals::default());
}

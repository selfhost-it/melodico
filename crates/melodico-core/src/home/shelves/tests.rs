use tempfile::TempDir;

use super::*;
use crate::db::testing::{LIBRARY, temp_db};

/// `LIBRARY` with its counts, user 1, and a second album of one track added later.
async fn library() -> (TempDir, Db) {
    let (dir, db) = temp_db().await;
    for sql in [
        LIBRARY,
        "INSERT INTO users (id, username, display_name) VALUES (1, 'anna', 'Anna');
         UPDATE albums SET track_count = 2, added_at = 100, dominant_color = '#102030';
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

/// Saves the queue of user 1: `ids`, the current one at `index`, `position` ms into it.
async fn queue(db: &Db, ids: &str, index: i64, position: i64) {
    sqlx::query(
        "INSERT OR REPLACE INTO play_queue
             (user_id, track_ids, current_index, position_ms, updated_at, changed_by)
         VALUES (1, ?, ?, ?, 0, 'Melodico web')",
    )
    .bind(ids)
    .bind(index)
    .bind(position)
    .execute(db.write())
    .await
    .unwrap();
}

/// The album, track, number and percent to resume.
async fn resumed(db: &Db) -> Option<(i64, i64, i64, i64)> {
    let last = last_played(db, 1).await.unwrap()?;
    let mut found = albums(db, &[last.album]).await.unwrap();
    let album = found.remove(&last.album)?;
    let resume = last.resume(album);
    Some((
        resume.album.id,
        resume.track_id,
        resume.track_number,
        resume.percent,
    ))
}

#[tokio::test]
async fn resume_is_the_album_of_the_saved_queue_where_it_stopped() {
    let (_dir, db) = library().await;
    let lengths = "UPDATE tracks SET duration_ms = 100000 WHERE id = 1;
                   UPDATE tracks SET duration_ms = 300000 WHERE id = 2;";
    sqlx::raw_sql(lengths).execute(db.write()).await.unwrap();
    assert_eq!(resumed(&db).await, None, "no queue");
    queue(&db, "[1,2]", 0, 50_000).await;
    assert_eq!(resumed(&db).await, Some((1, 1, 1, 13)));
    // Paused before the play counts: the track of the queue, not the last play.
    queue(&db, "[1,2]", 1, 100_000).await;
    assert_eq!(resumed(&db).await, Some((1, 2, 2, 50)));
    queue(&db, "[3,1,2]", 2, 0).await;
    // The whole album in album order, within a longer queue.
    assert_eq!(resumed(&db).await, Some((1, 2, 2, 25)));
    // The album shuffled, or split by another track: the tracks before did not play in order.
    queue(&db, "[2,1]", 0, 30_000).await;
    assert_eq!(resumed(&db).await, None, "shuffled");
    queue(&db, "[2,3,1]", 0, 0).await;
    assert_eq!(resumed(&db).await, None, "split");
    queue(&db, "[1,2]", 1, 296_000).await;
    assert_eq!(resumed(&db).await, None, "the album ended");
    queue(&db, "[2]", 0, 0).await;
    // A track alone is no album to resume.
    assert_eq!(resumed(&db).await, None);
    queue(&db, "[3]", 0, 40_000).await;
    // An album without length.
    assert_eq!(resumed(&db).await, Some((2, 3, 1, 0)));
    queue(&db, "[1,2]", 5, 0).await;
    assert_eq!(resumed(&db).await, None, "no current track");
    // A missing current track is no album to resume; a missing track elsewhere is not needed.
    queue(&db, "[1,2]", 0, 0).await;
    sqlx::raw_sql("UPDATE tracks SET missing_since = 1 WHERE id = 1")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(resumed(&db).await, None);
    queue(&db, "[2]", 0, 0).await;
    // The album of its present tracks.
    assert_eq!(resumed(&db).await, Some((1, 2, 1, 0)));
}

#[tokio::test]
async fn the_albums_added_last_come_first() {
    let (_dir, db) = library().await;
    assert_eq!(added(&db, 5).await.unwrap(), [2, 1]);
    assert_eq!(added(&db, 1).await.unwrap(), [2]);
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
    assert_eq!(album.dominant_color.as_deref(), Some("#102030"));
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

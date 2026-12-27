use super::*;
use crate::db::testing::{LIBRARY, USER_DATA, temp_db};

/// The library of `LIBRARY` (tracks 1 and 2; Anna disabled 2), users Anna (1) and Bruno (2), and a
/// third track, missing.
async fn library() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    let missing = "INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime,
                       fingerprint, track_no, title, sort_title, codec, container, is_lossless,
                       is_hires, missing_since)
                   VALUES (3, 1, 2, 'Artist/Album/03.flac', 1, 0, 'fp3', 3, 'Three', 'Three',
                           'flac', 'flac', 1, 0, 100)";
    for sql in [LIBRARY, USER_DATA, missing] {
        sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
    }
    (dir, db)
}

fn queue(track_ids: &[i64], current_index: i64, position_ms: i64) -> NewQueue {
    NewQueue {
        track_ids: track_ids.to_vec(),
        current_index,
        position_ms,
        client_id: None,
        sequence: None,
        automatic: false,
    }
}

fn ids(saved: &SavedQueue) -> Vec<i64> {
    saved.tracks.iter().map(|t| t.id).collect()
}

#[tokio::test]
async fn a_queue_never_saved_is_empty() {
    let (_dir, db) = library().await;
    assert_eq!(load(&db, 1).await.unwrap(), SavedQueue::default());
}

#[tokio::test]
async fn a_saved_queue_comes_back_as_the_user_sees_its_tracks() {
    let (_dir, db) = library().await;
    save(&db, 1, &queue(&[2, 1, 2], 1, 61_500), "melodico web")
        .await
        .unwrap();
    let saved = load(&db, 1).await.unwrap();
    assert_eq!(ids(&saved), [2, 1, 2]);
    assert_eq!((saved.current_index, saved.position_ms), (1, 61_500));
    assert_eq!(saved.changed_by.as_deref(), Some("melodico web"));
    assert!(saved.updated_at.is_some());
    assert!(saved.tracks[0].disabled, "Anna disabled track 2");
    assert_eq!(
        load(&db, 2).await.unwrap(),
        SavedQueue::default(),
        "per user"
    );

    save(&db, 1, &queue(&[1], 0, 0), "DSub").await.unwrap();
    let saved = load(&db, 1).await.unwrap();
    assert_eq!(
        (ids(&saved), saved.changed_by.as_deref()),
        (vec![1], Some("DSub"))
    );
    save(&db, 1, &queue(&[], 0, 0), "melodico web")
        .await
        .unwrap();
    assert_eq!(ids(&load(&db, 1).await.unwrap()), Vec::<i64>::new());
}

#[tokio::test]
async fn a_track_gone_from_the_library_is_left_out() {
    let (_dir, db) = library().await;
    save(&db, 1, &queue(&[3, 1, 99, 2], 3, 5_000), "melodico web")
        .await
        .unwrap();
    let saved = load(&db, 1).await.unwrap();
    assert_eq!(ids(&saved), [1, 2]);
    assert_eq!((saved.current_index, saved.position_ms), (1, 5_000));

    // The current track is gone: the next one is current, from its start.
    save(&db, 1, &queue(&[1, 3, 2], 1, 5_000), "melodico web")
        .await
        .unwrap();
    let saved = load(&db, 1).await.unwrap();
    assert_eq!((saved.current_index, saved.position_ms), (1, 0));

    // Nothing after it: the last one.
    save(&db, 1, &queue(&[1, 2, 3], 2, 5_000), "melodico web")
        .await
        .unwrap();
    let saved = load(&db, 1).await.unwrap();
    assert_eq!((saved.current_index, saved.position_ms), (1, 0));
}

#[tokio::test]
async fn a_queue_that_does_not_hold_together_is_refused() {
    let (_dir, db) = library().await;
    for bad in [
        queue(&[1, 2], 2, 0),
        queue(&[1, 2], -1, 0),
        queue(&[], 1, 0),
        queue(&[1], 0, -5),
    ] {
        let result = save(&db, 1, &bad, "melodico web").await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{bad:?}");
    }
    assert_eq!(load(&db, 1).await.unwrap(), SavedQueue::default());
}

#[tokio::test]
async fn the_queue_goes_with_its_user() {
    let (_dir, db) = library().await;
    save(&db, 2, &queue(&[1], 0, 0), "melodico web")
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = 2")
        .execute(db.write())
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM play_queue")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(left, 0);
}

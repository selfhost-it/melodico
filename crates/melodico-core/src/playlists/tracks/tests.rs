use super::*;
use crate::playlists::tests::{library, order};
use crate::playlists::{Edit, create, is_smart, show, update_with};

async fn playlist(db: &Db, tracks: &[i64]) -> i64 {
    let id = create(db, 1, "Test", "").await.unwrap();
    add(db, 1, id, tracks, None).await.unwrap();
    id
}

#[tokio::test]
async fn tracks_are_added_at_the_end_or_at_a_position_twice_too() {
    let (_dir, db) = library().await;
    let id = playlist(&db, &[1]).await;
    add(&db, 1, id, &[2, 1], None).await.unwrap();
    assert_eq!(order(&db, 1, id).await, [1, 2, 1]);
    add(&db, 1, id, &[2], Some(0)).await.unwrap();
    add(&db, 1, id, &[1, 1], Some(2)).await.unwrap();
    add(&db, 1, id, &[2], Some(6)).await.unwrap();
    assert_eq!(order(&db, 1, id).await, [2, 1, 1, 1, 2, 1, 2]);
    for (tracks, position) in [(&[][..], None), (&[1][..], Some(-1)), (&[1][..], Some(8))] {
        assert!(matches!(
            add(&db, 1, id, tracks, position).await,
            Err(Error::Invalid(_))
        ));
    }
    assert_eq!(add(&db, 1, id, &[1, 99], None).await, Err(Error::NotFound));
    assert_eq!(
        order(&db, 1, id).await.len(),
        7,
        "a refused add adds nothing"
    );
}

#[tokio::test]
async fn a_track_is_removed_by_its_position() {
    let (_dir, db) = library().await;
    let id = playlist(&db, &[1, 2, 1, 2]).await;
    remove(&db, 1, id, 1).await.unwrap();
    assert_eq!(order(&db, 1, id).await, [1, 1, 2]);
    remove(&db, 1, id, 2).await.unwrap();
    remove(&db, 1, id, 0).await.unwrap();
    assert_eq!(order(&db, 1, id).await, [1]);
    for out in [-1, 1] {
        assert!(matches!(
            remove(&db, 1, id, out).await,
            Err(Error::Invalid(_))
        ));
    }
    assert_eq!(order(&db, 1, id).await, [1]);
}

#[tokio::test]
async fn a_track_moves_to_the_top_up_down_or_anywhere() {
    let (_dir, db) = library().await;
    // Tracks 1 and 2 at positions 0..5; the added_at tells them apart.
    let id = playlist(&db, &[1, 2, 1, 2, 1]).await;
    sqlx::query("UPDATE playlist_tracks SET added_at = position")
        .execute(db.write())
        .await
        .unwrap();
    let added = |db: Db| async move {
        let page = show(&db, 1, id).await.unwrap();
        page.tracks.iter().map(|e| e.added_at).collect::<Vec<_>>()
    };
    move_to(&db, 1, id, 3, 0).await.unwrap(); // "Sposta in cima"
    assert_eq!(added(db.clone()).await, [3, 0, 1, 2, 4]);
    move_to(&db, 1, id, 2, 1).await.unwrap(); // "Sposta su"
    assert_eq!(added(db.clone()).await, [3, 1, 0, 2, 4]);
    move_to(&db, 1, id, 2, 3).await.unwrap(); // "Sposta giù"
    assert_eq!(added(db.clone()).await, [3, 1, 2, 0, 4]);
    move_to(&db, 1, id, 0, 4).await.unwrap();
    assert_eq!(added(db.clone()).await, [1, 2, 0, 4, 3]);
    move_to(&db, 1, id, 2, 2).await.unwrap();
    assert_eq!(added(db.clone()).await, [1, 2, 0, 4, 3]);
    for (from, to) in [(-1, 0), (5, 0), (0, 5), (0, -1)] {
        assert!(matches!(
            move_to(&db, 1, id, from, to).await,
            Err(Error::Invalid(_))
        ));
    }
    order(&db, 1, id).await;
}

#[tokio::test]
async fn reorders_at_the_same_time_leave_no_gap_and_the_last_wins() {
    let (_dir, db) = library().await;
    let id = playlist(&db, &[1, 2].repeat(8)).await;
    let mut tasks = Vec::new();
    for i in 0..40_i64 {
        let db = db.clone();
        tasks.push(tokio::spawn(async move {
            match i % 4 {
                0 => move_to(&db, 1, id, i % 8, 0).await.map(|_| ()),
                1 => move_to(&db, 1, id, 0, 5).await.map(|_| ()),
                2 => add(&db, 1, id, &[1], Some(3)).await.map(|_| ()),
                _ => remove(&db, 1, id, 3).await.map(|_| ()),
            }
        }));
    }
    for task in tasks {
        task.await.unwrap().unwrap();
    }
    let tracks = order(&db, 1, id).await;
    assert_eq!(tracks.len(), 16, "10 adds and 10 removes");
    // A, B, C: two moves at the same time apply one after the other, never mixed.
    let one = playlist(&db, &[1, 1, 1]).await;
    sqlx::query("UPDATE playlist_tracks SET added_at = position WHERE playlist_id = ?")
        .bind(one)
        .execute(db.write())
        .await
        .unwrap();
    let (a, b) = tokio::join!(move_to(&db, 1, one, 0, 2), move_to(&db, 1, one, 0, 1));
    a.unwrap();
    b.unwrap();
    let page = show(&db, 1, one).await.unwrap();
    let after: Vec<i64> = page.tracks.iter().map(|e| e.added_at).collect();
    // A to the end then the first (B) to the middle: C B A; or A to the middle then the first (B)
    // to the end: A C B.
    assert!(after == [2, 1, 0] || after == [0, 2, 1], "{after:?}");
}

#[tokio::test]
async fn a_smart_playlist_has_no_tracks_to_change() {
    let (_dir, db) = library().await;
    let id = create(&db, 1, "Smart", "").await.unwrap();
    sqlx::query("UPDATE playlists SET kind = 'smart' WHERE id = ?")
        .bind(id)
        .execute(db.write())
        .await
        .unwrap();
    assert!(matches!(
        add(&db, 1, id, &[1], None).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        remove(&db, 1, id, 0).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        replace(&db, 1, id, &[1]).await,
        Err(Error::Invalid(_))
    ));
    let rename = Edit::default();
    assert!(matches!(
        update_with(&db, 1, id, &rename, &[], &[1]).await,
        Err(Error::Invalid(_))
    ));
    assert_eq!(is_smart(&db, 1, id).await, Ok(true));
    assert_eq!(is_smart(&db, 2, id).await, Err(Error::NotFound));
}

#[tokio::test]
async fn the_tracks_are_replaced_all_at_once() {
    let (_dir, db) = library().await;
    let id = playlist(&db, &[1, 2]).await;
    assert_eq!(is_smart(&db, 1, id).await, Ok(false));
    replace(&db, 1, id, &[2, 2, 1]).await.unwrap();
    assert_eq!(order(&db, 1, id).await, [2, 2, 1]);
    assert_eq!(replace(&db, 1, id, &[1, 3]).await, Err(Error::NotFound));
    assert_eq!(
        order(&db, 1, id).await,
        [2, 2, 1],
        "a refused replace changes nothing"
    );
    replace(&db, 1, id, &[]).await.unwrap();
    assert_eq!(order(&db, 1, id).await, Vec::<i64>::new());
    assert_eq!(replace(&db, 2, id, &[1]).await, Err(Error::NotFound));
}

#[tokio::test]
async fn a_playlist_holds_at_most_10000_tracks() {
    let (_dir, db) = library().await;
    let id = playlist(&db, &[1]).await;
    let full = vec![2; usize::try_from(MAX_TRACKS).unwrap() - 1];
    add(&db, 1, id, &full, None).await.unwrap();
    assert!(matches!(
        add(&db, 1, id, &[1], Some(0)).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        replace(
            &db,
            1,
            id,
            &vec![1; usize::try_from(MAX_TRACKS).unwrap() + 1]
        )
        .await,
        Err(Error::Invalid(_))
    ));
    let edit = Edit::default();
    let remove = [9999, 0, 0];
    assert_eq!(
        update_with(&db, 1, id, &edit, &remove, &[1, 1, 1]).await,
        Err(Error::Invalid("a playlist holds at most 10000 tracks"))
    );
    assert_eq!(order(&db, 1, id).await.len(), 10_000, "nothing changed");
    update_with(&db, 1, id, &edit, &remove, &[1, 1])
        .await
        .unwrap();
    let expected = [vec![2; 9998], vec![1; 2]].concat();
    assert_eq!(order(&db, 1, id).await, expected);
}

/// Compare a single deletion and a batch against the same full playlist.
#[tokio::test]
#[ignore = "manual timing on an idle machine"]
async fn time_playlist_removals() {
    let (dir, db) = library().await;
    let id = create(&db, 1, "Mix", "").await.unwrap();
    let wal = dir.path().join("melodico.db-wal");
    let changes = || sqlx::query_scalar::<_, i64>("SELECT total_changes()").fetch_one(db.write());
    let full = [1, 2].repeat(5000);
    for (case, positions) in [
        ("one", vec![0]),
        ("ends", vec![0, MAX_TRACKS - 1]),
        ("middle", vec![0, MAX_TRACKS / 2 - 1]),
        ("first100", (0..100).collect()),
        ("sparse100", (0..MAX_TRACKS).step_by(100).collect()),
        ("alternate", (0..MAX_TRACKS).step_by(2).collect()),
        ("all", (0..MAX_TRACKS).collect()),
    ] {
        for run in 0..=5 {
            replace(&db, 1, id, &full).await.unwrap();
            let mut expected = entries(&db, id).await;
            expected.retain(|row| positions.binary_search(&row.1).is_err());
            for (i, row) in (0..).zip(&mut expected) {
                row.1 = i;
            }
            sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                .execute(db.write())
                .await
                .unwrap();
            assert_eq!(wal.metadata().unwrap().len(), 0);
            let before = changes().await.unwrap();
            let start = std::time::Instant::now();
            update_with(&db, 1, id, &Edit::default(), &positions, &[])
                .await
                .unwrap();
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            let writes = changes().await.unwrap() - before;
            let bytes = wal.metadata().unwrap().len();
            println!("{case} run={run} {ms:.3} ms {writes} changes {bytes} WAL bytes");
            assert_eq!(writes, MAX_TRACKS + 1, "one change per entry plus metadata");
            assert_eq!(entries(&db, id).await, expected);
        }
    }
}

async fn entries(db: &Db, id: i64) -> Vec<(i64, i64, i64, i64)> {
    sqlx::query_as(
        "SELECT id, position, track_id, added_at FROM playlist_tracks
         WHERE playlist_id = ? ORDER BY position",
    )
    .bind(id)
    .fetch_all(db.read())
    .await
    .unwrap()
}

#[tokio::test]
async fn removing_positions_keeps_every_other_entry_in_order() {
    let (_dir, db) = library().await;
    let other = playlist(&db, &[1, 2, 1]).await;
    let unchanged = entries(&db, other).await;
    let id = create(&db, 1, "Mix", "").await.unwrap();
    for remove in [
        &[][..],
        &[2, 2],
        &[5, 0, 5],
        &[4, 2, 3, 2],
        &[1, 4],
        &[2, 0, 4, 2],
        &[3, 5, 1],
        &[4, 5],
        &[0, 1, 2, 3, 4, 5],
    ] {
        // Deliberately different row and playlist orders, duplicates, missing and gone tracks.
        sqlx::query("DELETE FROM playlist_tracks WHERE playlist_id = ?")
            .bind(id)
            .execute(db.write())
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO playlist_tracks(playlist_id, position, track_id, added_at)
             VALUES (?1,3,1,13), (?1,2,2,12), (?1,1,3,11),
                    (?1,0,1,10), (?1,5,1,15), (?1,4,99,14)",
        )
        .bind(id)
        .execute(db.write())
        .await
        .unwrap();
        let mut expected = entries(&db, id).await;
        expected.retain(|row| !remove.contains(&row.1));
        for (i, row) in (0..).zip(&mut expected) {
            row.1 = i;
        }
        update_with(&db, 1, id, &Edit::default(), remove, &[])
            .await
            .unwrap();
        assert_eq!(entries(&db, id).await, expected, "{remove:?}");
        assert_eq!(entries(&db, other).await, unchanged);
    }
}

#[tokio::test]
async fn a_failed_splice_rolls_back_even_after_the_removals() {
    let (_dir, db) = library().await;
    let id = playlist(&db, &[1, 2, 1, 2]).await;
    let original = entries(&db, id).await;
    let edit = Edit {
        name: Some("New".into()),
        ..Edit::default()
    };
    for bad in [-1, 4] {
        assert_eq!(
            update_with(&db, 1, id, &edit, &[2, bad, 0], &[3]).await,
            Err(Error::Invalid(
                "positions go from 0 to the length of the playlist - 1"
            ))
        );
    }
    let remove = [2, 0, 2];
    assert_eq!(
        update_with(&db, 1, id, &edit, &remove, &[1, 3]).await,
        Err(Error::NotFound)
    );
    sqlx::query(
        "CREATE TRIGGER refuse BEFORE INSERT ON playlist_tracks
         WHEN new.track_id = 2 BEGIN SELECT raise(ABORT, 'refused'); END",
    )
    .execute(db.write())
    .await
    .unwrap();
    assert!(matches!(
        update_with(&db, 1, id, &edit, &remove, &[1, 2]).await,
        Err(Error::Internal(_))
    ));
    assert_eq!(entries(&db, id).await, original);
    assert_eq!(show(&db, 1, id).await.unwrap().summary.name, "Test");
}

#[tokio::test]
async fn consecutive_batches_append_after_the_current_last_entry() {
    let (_dir, db) = library().await;
    let id = crate::playlists::create_with(&db, 1, "Mix", "", &[1, 2])
        .await
        .unwrap();
    add(&db, 1, id, &[1, 1], None).await.unwrap();
    add(&db, 1, id, &[2, 1], Some(4)).await.unwrap();
    update_with(&db, 1, id, &Edit::default(), &[], &[2, 2])
        .await
        .unwrap();
    assert_eq!(order(&db, 1, id).await, [1, 2, 1, 1, 2, 1, 2, 2]);
    assert_eq!(
        add(&db, 1, id, &[3], Some(9)).await,
        Err(Error::Invalid(
            "the position goes from 0 to the length of the playlist"
        ))
    );
    replace(&db, 1, id, &[2, 1]).await.unwrap();
    add(&db, 1, id, &[2, 2], None).await.unwrap();
    assert_eq!(order(&db, 1, id).await, [2, 1, 2, 2]);
}

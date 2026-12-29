use super::*;
use crate::db::Db;
use crate::db::testing::{LIBRARY, USER_DATA, temp_db};

/// The library of `LIBRARY`, its users Anna (1) and Bruno (2), and a third track, missing.
pub(crate) async fn library() -> (tempfile::TempDir, Db) {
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

/// The track ids of the playlist `id` by position, as its owner sees it.
pub(crate) async fn order(db: &Db, owner: i64, id: i64) -> Vec<i64> {
    let page = show(db, owner, id).await.unwrap();
    for (i, entry) in page.tracks.iter().enumerate() {
        assert_eq!(
            entry.position,
            i64::try_from(i).unwrap(),
            "no gap, no double"
        );
    }
    page.tracks.iter().map(|e| e.track_id).collect()
}

fn names(list: &[Summary]) -> Vec<&str> {
    list.iter().map(|p| p.name.as_str()).collect()
}

#[tokio::test]
async fn a_user_sees_their_playlists_and_the_shared_ones_the_last_changed_first() {
    let (_dir, db) = library().await;
    let mine = create(&db, 1, "Mine", "").await.unwrap();
    let private = create(&db, 2, "Private", "").await.unwrap();
    let shared = create(&db, 2, "Shared", "").await.unwrap();
    let edit = Edit {
        shared: Some(true),
        ..Edit::default()
    };
    update(&db, 2, shared, &edit).await.unwrap();
    sqlx::query("UPDATE playlists SET updated_at = id")
        .execute(db.write())
        .await
        .unwrap();
    let list = list(&db, 1).await.unwrap();
    assert_eq!(names(&list), ["Shared", "Mine"]);
    assert_eq!((list[0].mine, list[0].owner.as_str()), (false, "Bruno"));
    assert_eq!((list[1].mine, list[1].shared), (true, false));
    add(&db, 1, mine, &[1], None).await.unwrap();
    assert_eq!(
        names(&super::list(&db, 1).await.unwrap()),
        ["Mine", "Shared"]
    );
    assert_eq!(show(&db, 1, private).await, Err(Error::NotFound));
    assert_eq!(show(&db, 1, shared).await.unwrap().summary.name, "Shared");
}

#[tokio::test]
async fn a_missing_track_stays_in_the_list_as_unavailable() {
    let (_dir, db) = library().await;
    let id = create(&db, 1, "With a gap", "").await.unwrap();
    add(&db, 1, id, &[1, 2], None).await.unwrap();
    sqlx::query("INSERT INTO playlist_tracks (playlist_id, position, track_id) VALUES (?, 2, 3), (?, 3, 99)")
        .bind(id)
        .bind(id)
        .execute(db.write())
        .await
        .unwrap();
    let page = show(&db, 1, id).await.unwrap();
    let available: Vec<bool> = page.tracks.iter().map(|e| e.track.is_some()).collect();
    assert_eq!(available, [true, true, false, false]);
    assert_eq!(page.summary.track_count, 4);
    let first = page.tracks[0].track.as_ref().unwrap();
    assert_eq!(
        (first.title.as_str(), first.rating),
        ("One", Some(5)),
        "Anna's data"
    );
    let lengths =
        sqlx::query_scalar::<_, i64>("SELECT sum(duration_ms) FROM tracks WHERE id IN (1, 2)")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(page.summary.duration_ms, lengths);
    assert_eq!(
        add(&db, 1, id, &[3], None).await,
        Err(Error::NotFound),
        "a missing track is not added"
    );
}

#[tokio::test]
async fn only_the_owner_changes_a_playlist() {
    let (_dir, db) = library().await;
    let id = create(&db, 2, "Bruno's", "").await.unwrap();
    add(&db, 2, id, &[1, 2], None).await.unwrap();
    for shared in [false, true] {
        let expected = if shared {
            Error::NotOwner
        } else {
            Error::NotFound
        };
        let edit = Edit {
            shared: Some(shared),
            ..Edit::default()
        };
        update(&db, 2, id, &edit).await.unwrap();
        let rename = Edit {
            name: Some("Anna's".into()),
            ..Edit::default()
        };
        assert_eq!(update(&db, 1, id, &rename).await, Err(expected.clone()));
        assert_eq!(add(&db, 1, id, &[1], None).await, Err(expected.clone()));
        assert_eq!(remove(&db, 1, id, 0).await, Err(expected.clone()));
        assert_eq!(move_to(&db, 1, id, 0, 1).await, Err(expected.clone()));
        assert_eq!(delete(&db, 1, id).await, Err(expected));
    }
    assert_eq!(order(&db, 2, id).await, [1, 2]);
    assert_eq!(show(&db, 2, id).await.unwrap().summary.name, "Bruno's");
}

#[tokio::test]
async fn playlist_starts_are_private_to_the_listener_and_leave_modification_order_alone() {
    let (_dir, db) = library().await;
    let mix = create(&db, 1, "Mix", "").await.unwrap();
    assert!(!played(&db, 2, mix).await.unwrap());
    assert!(!played(&db, 1, 999).await.unwrap());
    update(
        &db,
        1,
        mix,
        &Edit {
            shared: Some(true),
            ..Edit::default()
        },
    )
    .await
    .unwrap();
    create(&db, 2, "Newer", "").await.unwrap();
    assert_eq!(list(&db, 2).await.unwrap()[1].played_at, None);
    assert!(played(&db, 2, mix).await.unwrap());
    let first = list(&db, 2).await.unwrap();
    assert_eq!(names(&first), ["Newer", "Mix"]);
    assert!(first[1].played_at.unwrap() > 0);
    assert_eq!(show(&db, 1, mix).await.unwrap().summary.played_at, None);

    // Advance from a known timestamp without sleeping across a second boundary.
    sqlx::query("UPDATE playlist_plays SET played_at = 1")
        .execute(db.write())
        .await
        .unwrap();
    assert!(played(&db, 2, mix).await.unwrap());
    assert!(list(&db, 2).await.unwrap()[1].played_at.unwrap() > 1);
    assert!(played(&db, 1, mix).await.unwrap());
    delete(&db, 1, mix).await.unwrap();
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM playlist_plays")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(remaining, 0);
}

#[tokio::test]
async fn the_home_shelf_matches_the_first_four_owned_summaries() {
    let (_dir, db) = library().await;
    let other = create_with(&db, 2, "Other", "", &[1]).await.unwrap();
    sqlx::query("UPDATE playlists SET shared = 1, updated_at = 9 WHERE id = ?")
        .bind(other)
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(recent_mine(&db, 1, 4).await.unwrap(), Vec::<Summary>::new());

    sqlx::query("UPDATE tracks SET duration_ms = 1000 * id")
        .execute(db.write())
        .await
        .unwrap();
    let first = create(&db, 1, "First", "Mixed availability").await.unwrap();
    sqlx::query(
        "INSERT INTO playlist_tracks (playlist_id, position, track_id)
         VALUES (?1, 0, 1), (?1, 1, 3), (?1, 2, 99)",
    )
    .bind(first)
    .execute(db.write())
    .await
    .unwrap();
    assert!(played(&db, 1, first).await.unwrap());
    let one = show(&db, 1, first).await.unwrap().summary;
    assert_eq!((one.track_count, one.duration_ms), (3, 1000));
    assert_eq!(recent_mine(&db, 1, 4).await.unwrap(), [one]);

    let rules = smart::Definition {
        v: smart::VERSION,
        matching: smart::Match::All,
        rules: vec![],
        order: smart::Order::Title,
        limit: Some(1),
    };
    let second = smart::create(&db, 1, "Smart", "", &rules).await.unwrap();
    let third = create(&db, 1, "Third", "").await.unwrap();
    let fourth = create(&db, 1, "Fourth", "").await.unwrap();
    let mut ids = vec![second, fourth, third, first];
    for add_fifth in [false, true] {
        if add_fifth {
            let fifth = create(&db, 1, "Fifth", "").await.unwrap();
            ids = vec![second, fifth, fourth, third];
        }
        sqlx::query(
            "UPDATE playlists SET shared = (id = ?1), updated_at = CASE WHEN id = ?1 THEN 2 ELSE 1 END
             WHERE owner_id = 1",
        )
        .bind(second)
        .execute(db.write())
        .await
        .unwrap();
        let mut expected = list(&db, 1).await.unwrap();
        assert_eq!(expected.remove(0).id, other);
        expected.truncate(4);
        let shelf = recent_mine(&db, 1, 4).await.unwrap();
        assert_eq!(shelf, expected);
        assert_eq!(shelf.iter().map(|p| p.id).collect::<Vec<_>>(), ids);
        assert_eq!(shelf[0].track_count, 1);
    }

    // Delete between the summary read and the rule lookup. The fifth stays off the shelf.
    let mut selected = recent_mine(&db, 1, 4).await.unwrap();
    delete(&db, 1, second).await.unwrap();
    let left = read::counted(&db, selected.clone()).await.unwrap();
    selected.remove(0);
    assert_eq!(left, selected);
}

#[tokio::test]
async fn only_the_deleted_smart_playlists_disappear_during_counting() {
    let (_dir, db) = library().await;
    let rules = smart::Definition {
        v: smart::VERSION,
        matching: smart::Match::All,
        rules: vec![],
        order: smart::Order::Title,
        limit: None,
    };
    let first = smart::create(&db, 1, "First", "", &rules).await.unwrap();
    create(&db, 1, "Manual", "").await.unwrap();
    let middle = smart::create(&db, 1, "Middle", "", &rules).await.unwrap();
    let last = smart::create(&db, 1, "Last", "", &rules).await.unwrap();
    let selected = list(&db, 1).await.unwrap();
    assert_eq!(
        read::counted(&db, selected.clone()).await.unwrap(),
        selected
    );
    delete(&db, 1, first).await.unwrap();
    delete(&db, 1, last).await.unwrap();
    let remaining = read::counted(&db, selected).await.unwrap();
    assert_eq!(remaining, list(&db, 1).await.unwrap());
    assert_eq!(remaining[0].id, middle);
    assert_eq!(remaining.len(), 2);
}

#[tokio::test]
#[ignore = "manual timing on an idle machine"]
async fn time_playlist_lists_and_appends() {
    for size in [4, 1000] {
        let (_dir, db) = library().await;
        sqlx::query(
            r#"WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<?)
               INSERT INTO playlists(owner_id, name, kind, rules, sort)
               SELECT 1, 'Mix', 'smart', '{"v":1,"match":"all","order":"title","rules":[]}', 'title'
               FROM n"#,
        )
        .bind(i64::try_from(size).unwrap())
        .execute(db.write())
        .await
        .unwrap();
        for run in 0..=5 {
            let start = std::time::Instant::now();
            let lists = list(&db, 1).await.unwrap();
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(lists.len(), size);
            assert!(lists.iter().all(|p| p.track_count == 1));
            println!("lists={size} run={run} {ms:.3} ms");
        }
    }

    let (_dir, db) = library().await;
    let id = create(&db, 1, "Append", "").await.unwrap();
    let initial = vec![1; 9000];
    for run in 0..=5 {
        replace(&db, 1, id, &initial).await.unwrap();
        let start = std::time::Instant::now();
        for _ in 0..100 {
            add(&db, 1, id, &[2; 10], None).await.unwrap();
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(list(&db, 1).await.unwrap()[0].track_count, 10_000);
        println!("append run={run} {ms:.3} ms");
    }
}

#[tokio::test]
async fn only_the_owner_counts_unavailable_positions_and_copies_keep_the_names() {
    let (_dir, db) = library().await;
    let id = create(&db, 1, "Manual", "").await.unwrap();
    let share = Edit {
        shared: Some(true),
        ..Edit::default()
    };
    update(&db, 1, id, &share).await.unwrap();
    assert_eq!(list(&db, 1).await.unwrap()[0].unavailable_count, Some(0));
    add(&db, 1, id, &[1, 2, 1], None).await.unwrap();
    sqlx::query("UPDATE tracks SET missing_since=10 WHERE id=1")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(list(&db, 1).await.unwrap()[0].unavailable_count, Some(2));
    assert_eq!(list(&db, 2).await.unwrap()[0].unavailable_count, None);
    sqlx::query("UPDATE tracks SET missing_since=NULL WHERE id=1")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(list(&db, 1).await.unwrap()[0].unavailable_count, Some(0));
    sqlx::query("DELETE FROM tracks WHERE id=1")
        .execute(db.write())
        .await
        .unwrap();
    let duplicate = copy(&db, 2, id).await.unwrap();
    let page = show(&db, 2, duplicate).await.unwrap();
    assert_eq!(page.summary.unavailable_count, Some(2));
    assert_eq!(order(&db, 2, duplicate).await, [1, 2, 1]);
    let names: Vec<(String, String)> = sqlx::query_as(
        "SELECT last_title,last_artist FROM playlist_tracks WHERE playlist_id=? AND track_id=1",
    )
    .bind(duplicate)
    .fetch_all(db.read())
    .await
    .unwrap();
    assert_eq!(
        names,
        vec![("One".to_owned(), "Artist, Guest".to_owned()); 2]
    );
}

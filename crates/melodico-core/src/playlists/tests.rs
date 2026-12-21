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

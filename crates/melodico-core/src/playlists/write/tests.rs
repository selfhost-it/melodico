use super::*;
use crate::playlists::tests::{library, order};
use crate::playlists::{add, list, show};

#[tokio::test]
async fn a_playlist_is_created_renamed_and_deleted() {
    let (_dir, db) = library().await;
    let id = create(&db, 1, "  Road trip ", " For the car ")
        .await
        .unwrap();
    let page = show(&db, 1, id).await.unwrap().summary;
    assert_eq!(
        (
            page.name.as_str(),
            page.description.as_str(),
            page.kind.as_str()
        ),
        ("Road trip", "For the car", "manual")
    );
    assert_eq!(
        (page.shared, page.track_count, page.duration_ms),
        (false, 0, 0)
    );
    let edit = Edit {
        name: Some("In macchina".into()),
        ..Edit::default()
    };
    assert_eq!(
        update(&db, 1, id, &edit).await,
        Ok(Changed { id, shared: false })
    );
    let page = show(&db, 1, id).await.unwrap().summary;
    assert_eq!(
        (page.name.as_str(), page.description.as_str()),
        ("In macchina", "For the car")
    );
    let share = Edit {
        shared: Some(true),
        ..Edit::default()
    };
    assert_eq!(
        update(&db, 1, id, &share).await,
        Ok(Changed { id, shared: true })
    );
    add(&db, 1, id, &[1, 2], None).await.unwrap();
    assert_eq!(delete(&db, 1, id).await, Ok(Changed { id, shared: true }));
    assert_eq!(list(&db, 1).await.unwrap(), Vec::new());
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM playlist_tracks")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(left, 0, "the tracks go with the playlist");
    assert_eq!(delete(&db, 1, id).await, Err(Error::NotFound));
}

#[tokio::test]
async fn a_wrong_name_or_description_is_refused() {
    let (_dir, db) = library().await;
    for wrong in ["", "   ", &"x".repeat(201)] {
        assert!(
            matches!(create(&db, 1, wrong, "").await, Err(Error::Invalid(_))),
            "{wrong:?}"
        );
    }
    let long = "x".repeat(2001);
    assert!(matches!(
        create(&db, 1, "Name", &long).await,
        Err(Error::Invalid(_))
    ));
    let id = create(&db, 1, &"é".repeat(200), &"d".repeat(2000))
        .await
        .unwrap();
    let edit = Edit {
        name: Some(String::new()),
        ..Edit::default()
    };
    assert!(matches!(
        update(&db, 1, id, &edit).await,
        Err(Error::Invalid(_))
    ));
}

#[tokio::test]
async fn a_copy_belongs_to_whoever_saves_it() {
    let (_dir, db) = library().await;
    let id = create(&db, 2, "Bruno's", "Jazz").await.unwrap();
    add(&db, 2, id, &[2, 1, 2], None).await.unwrap();
    assert_eq!(copy(&db, 1, id).await, Err(Error::NotFound), "not shared");
    let share = Edit {
        shared: Some(true),
        ..Edit::default()
    };
    update(&db, 2, id, &share).await.unwrap();
    let mine = copy(&db, 1, id).await.unwrap();
    let page = show(&db, 1, mine).await.unwrap().summary;
    assert_eq!(
        (page.name.as_str(), page.description.as_str(), page.owner_id),
        ("Bruno's", "Jazz", 1)
    );
    assert_eq!((page.mine, page.shared), (true, false));
    assert_eq!(order(&db, 1, mine).await, [2, 1, 2]);
    add(&db, 1, mine, &[1], Some(0)).await.unwrap();
    assert_eq!(order(&db, 1, mine).await, [1, 2, 1, 2]);
    assert_eq!(order(&db, 2, id).await, [2, 1, 2], "the original stays");
    let own = copy(&db, 2, id).await.unwrap();
    assert_eq!(order(&db, 2, own).await, [2, 1, 2]);
}

#[tokio::test]
async fn a_playlist_is_created_with_its_tracks_and_changed_at_once() {
    let (_dir, db) = library().await;
    let id = create_with(&db, 1, "Mix", "", &[2, 1, 2]).await.unwrap();
    assert_eq!(order(&db, 1, id).await, [2, 1, 2]);
    assert_eq!(
        create_with(&db, 1, "Gone", "", &[1, 3]).await,
        Err(Error::NotFound)
    );
    assert_eq!(
        list(&db, 1).await.unwrap().len(),
        1,
        "no playlist without its tracks"
    );
    let edit = Edit {
        name: Some("Mix 2".into()),
        ..Edit::default()
    };
    update_with(&db, 1, id, &edit, &[2, 0, 2], &[1])
        .await
        .unwrap();
    assert_eq!(order(&db, 1, id).await, [1, 1]);
    let never = Edit {
        name: Some("Never".into()),
        ..Edit::default()
    };
    for (positions, tracks) in [
        (&[2][..], &[][..]),
        (&[-1][..], &[][..]),
        (&[][..], &[3][..]),
    ] {
        assert!(
            update_with(&db, 1, id, &never, positions, tracks)
                .await
                .is_err(),
            "{positions:?} {tracks:?}"
        );
    }
    assert_eq!(
        order(&db, 1, id).await,
        [1, 1],
        "a refused change changes nothing"
    );
    let page = show(&db, 1, id).await.unwrap().summary;
    assert_eq!(page.name, "Mix 2");
    let other = update_with(&db, 2, id, &Edit::default(), &[0], &[]).await;
    assert_eq!(other, Err(Error::NotFound));
}

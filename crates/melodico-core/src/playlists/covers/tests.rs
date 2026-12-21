use super::*;
use crate::playlists::{Choice, choose, cover_files, create, delete, tests::library};

#[tokio::test]
async fn history_is_local_to_a_playlist_and_survives_switching_to_the_collage() {
    let (_dir, db) = library().await;
    let id = create(&db, 1, "Mix", "").await.unwrap();
    let other = create(&db, 1, "Other", "").await.unwrap();
    let file = CoverFile {
        reference: "one.jpg".into(),
        hash: "one".into(),
    };
    let c = NewCover::upload(&file, Some("one.png"));
    assert_eq!(add(&db, 2, false, id, &c).await, Err(Error::NotFound));
    let first = add(&db, 1, false, id, &c).await.unwrap();
    let second = add(
        &db,
        1,
        false,
        id,
        &NewCover {
            source: "ai",
            description: Some("Sun"),
            original_name: None,
            ..c
        },
    )
    .await
    .unwrap();
    let image = first.id;
    assert_eq!(
        list(&db, 1, false, id).await.unwrap().images,
        [second, first]
    );
    assert_eq!(
        choose(&db, 1, false, other, Choice::Image(image)).await,
        Err(Error::NotFound)
    );
    assert_eq!(
        choose(&db, 2, false, id, Choice::Image(image)).await,
        Err(Error::NotFound)
    );
    let active = || {
        sqlx::query_as::<_, (String, Option<i64>, Option<String>, Option<String>)>(
            "SELECT cover_kind,cover_id,cover_ref,cover_hash FROM playlists WHERE id=?",
        )
        .bind(id)
        .fetch_one(db.read())
    };
    choose(&db, 1, false, id, Choice::Image(image))
        .await
        .unwrap();
    assert_eq!(
        active().await.unwrap(),
        (
            "upload".into(),
            Some(image),
            Some("one.jpg".into()),
            Some("one".into())
        )
    );
    choose(&db, 1, false, id, Choice::Collage).await.unwrap();
    assert_eq!(
        active().await.unwrap(),
        ("collage".into(), None, None, None)
    );
    assert_eq!(cover_files(&db).await.unwrap(), ["one.jpg"]);
    choose(&db, 1, false, id, Choice::Image(image))
        .await
        .unwrap();
    delete(&db, 1, id).await.unwrap();
    assert!(matches!(
        list(&db, 1, false, id).await,
        Err(Error::NotFound)
    ));
    assert_eq!(cover_files(&db).await.unwrap(), Vec::<String>::new());
}

use super::*;
use crate::db::testing::temp_db;

#[tokio::test]
async fn aliases_rename_then_merge_with_existing_catalog_rows() {
    let (_dir, db) = temp_db().await;
    let mut tx = db.begin_write().await.unwrap();
    let mut w = Work {
        id: "old".into(),
        aliases: vec![],
        title: "Title".into(),
        subtitle: None,
        description: None,
        first_publish_year: None,
        subjects: vec![],
        cover_ids: vec![],
        author_ids: vec![],
        links: vec![],
        fetched_at: 12,
    };
    let old = upsert_work(&mut tx, "p", &w, None, 0).await.unwrap();
    w.id = "next".into();
    w.aliases.push("old".into());
    assert_eq!(upsert_work(&mut tx, "p", &w, None, 0).await.unwrap(), old);
    let mut edition = Edition {
        id: "e".into(),
        aliases: vec![],
        work_id: None,
        title: "Edition".into(),
        subtitle: None,
        isbn_10: vec![],
        isbn_13: vec![],
        languages: vec![],
        publishers: vec![],
        publish_date: None,
        pages: None,
        physical_format: None,
        cover_ids: vec![],
        external_ids: BTreeMap::new(),
        fetched_at: 13,
    };
    let e = upsert_edition(&mut tx, old, "p", &edition).await.unwrap();
    sqlx::query(
        "INSERT INTO audiobooks(folder_path,title,duration_ms,kind) VALUES('a','Title',1,'files')",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query("INSERT INTO audiobook_imports(book_id,work_id,edition_id,mode,use_cover,imported_at) VALUES(1,?,?,'fill',0,1)").bind(old).bind(e).execute(&mut *tx).await.unwrap();
    w.id = "new".into();
    let new = upsert_work(&mut tx, "p", &w, None, 1).await.unwrap();
    assert_ne!(old, new);
    w.aliases.push("next".into());
    assert_eq!(upsert_work(&mut tx, "p", &w, None, 1).await.unwrap(), new);
    edition.id = "f".into();
    let canonical = upsert_edition(&mut tx, new, "p", &edition).await.unwrap();
    edition.aliases.push("e".into());
    assert_eq!(
        upsert_edition(&mut tx, new, "p", &edition).await.unwrap(),
        canonical
    );
    let refs: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT work_id,edition_id,(SELECT count(*) FROM book_works),
        (SELECT count(*) FROM book_editions) FROM audiobook_imports",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(refs, (new, canonical, 1, 1));
}

#[tokio::test]
async fn author_merge_preserves_a_photo_and_bibliography() {
    let (_dir, db) = temp_db().await;
    let mut tx = db.begin_write().await.unwrap();
    let mut author = Author {
        id: "a".into(),
        aliases: vec![],
        name: "Author".into(),
        alternate_names: vec!["Alias".into()],
        bio: Some("Bio".into()),
        birth_date: None,
        death_date: None,
        photo_ids: vec![4],
        links: vec![],
        external_ids: BTreeMap::from([("wikidata".into(), "123".into())]),
        fetched_at: 10,
    };
    let works = [WorkRef {
        id: "w".into(),
        title: "Title".into(),
        cover_id: Some(2),
    }];
    let image = Image {
        reference: "4".into(),
        hash: "hash".into(),
    };
    let old = upsert_author(&mut tx, "p", &author, Some(&image), Some((&works, 100)))
        .await
        .unwrap();
    sqlx::query("INSERT INTO audiobook_authors(name, book_author_id) VALUES('Local', ?)")
        .bind(old)
        .execute(&mut *tx)
        .await
        .unwrap();
    author.id = "b".into();
    let new = upsert_author(&mut tx, "p", &author, None, None)
        .await
        .unwrap();
    author.aliases.push("a".into());
    assert_eq!(
        upsert_author(&mut tx, "p", &author, None, None)
            .await
            .unwrap(),
        new
    );
    tx.commit().await.unwrap();
    let linked: i64 = sqlx::query_scalar("SELECT book_author_id FROM audiobook_authors")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(linked, new);
    assert!(author_record(&db, old).await.unwrap().is_none());
    let saved = author_record(&db, new).await.unwrap().unwrap();
    assert_eq!(saved.works, works);
    assert_eq!(saved.works_total, Some(100));
    assert_eq!(saved.photo.as_deref(), Some("hash"));
    assert_eq!(saved.external_ids, author.external_ids);
    assert_eq!(saved.alternate_names, ["Alias"]);
}

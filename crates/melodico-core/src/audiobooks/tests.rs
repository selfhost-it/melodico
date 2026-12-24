use super::*;
use crate::db::testing::temp_db;

#[tokio::test]
async fn detail_reports_the_import_and_its_provider_ids() {
    let (_dir, db) = temp_db().await;
    sqlx::query("INSERT INTO audiobooks(folder_path,title,kind,duration_ms) VALUES('Book','Book','files',10)").execute(db.write()).await.unwrap();
    assert!(detail(&db, 1, 1).await.unwrap().import.is_none());
    sqlx::raw_sql("INSERT INTO book_works(provider,provider_id,title,fetched_at) VALUES('p','w','Work',10);
        INSERT INTO book_editions(work_id,provider,provider_id,title,fetched_at) VALUES(1,'p','e','Edition',11);
        INSERT INTO audiobook_imports(book_id,work_id,edition_id,mode,use_cover,imported_at) VALUES(1,1,1,'replace',1,12);").execute(db.write()).await.unwrap();
    let import = detail(&db, 1, 1).await.unwrap().import.unwrap();
    assert_eq!(import.provider, "p");
    assert_eq!(import.work_id, "w");
    assert_eq!(import.edition_id.as_deref(), Some("e"));
    assert_eq!(import.fetched_at, 10);
    assert!(import.use_cover);
    assert!(!import.cover_imported);
    sqlx::query(
        "UPDATE audiobooks SET cover_source='folder',cover_ref='local.jpg',cover_hash='local',
         override_values=json_object('cover_hash','imported','cover_ref','remote.jpg') WHERE id=1",
    )
    .execute(db.write())
    .await
    .unwrap();
    let import = detail(&db, 1, 1).await.unwrap().import.unwrap();
    assert!(import.cover_imported);
    let card = list(&db, 1, &AudiobookQuery::default()).await.unwrap();
    assert_eq!(card.items[0].cover_hash.as_deref(), Some("imported"));
    assert_eq!(
        cover(&db, 1).await.unwrap(),
        ("openlibrary".into(), "remote.jpg".into(), "imported".into())
    );
}

#[tokio::test]
async fn count_and_pages_share_literal_unicode_search_and_exact_narrator() {
    let (_dir, db) = temp_db().await;
    sqlx::query(
        r#"INSERT INTO audiobooks(folder_path,title,narrators,kind,duration_ms,missing_since)
           VALUES ('a','Città.','["Mia Vale"]','files',10,NULL),
                  ('b','Città.','["Mia"]','files',10,NULL),
                  ('c','Città!','["Mia"]','files',10,NULL),
                  ('d','Città.','["Mia"]','files',10,1),
                  ('e','Città.','["Ada","Mia"]','files',10,NULL)"#,
    )
    .execute(db.write())
    .await
    .unwrap();
    let mut query = AudiobookQuery {
        q: Some(" CITTÀ. ".into()),
        narrator: Some("Mia".into()),
        limit: Some(1),
        ..Default::default()
    };
    for (offset, id) in [(0, 2), (1, 5)] {
        query.offset = Some(offset);
        let page = list(&db, 1, &query).await.unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].id, id);
    }
}

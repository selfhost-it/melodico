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
        "UPDATE audiobooks SET override_values=json_object('cover_hash','imported') WHERE id=1",
    )
    .execute(db.write())
    .await
    .unwrap();
    let import = detail(&db, 1, 1).await.unwrap().import.unwrap();
    assert!(import.cover_imported);
}

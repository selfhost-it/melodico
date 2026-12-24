use super::{Db, MIGRATOR, Migrator};

#[tokio::test]
async fn existing_audiobook_files_start_without_analysis_and_keep_their_ids() {
    let dir = tempfile::tempdir().unwrap();
    let migrations = MIGRATOR
        .iter()
        .filter(|m| m.version < 50)
        .cloned()
        .collect();
    let db = Db::open_with(dir.path(), &Migrator::with_migrations(migrations))
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO audiobooks (id,folder_path,title,kind,duration_ms) VALUES(5,'Story','Story','files',1000);
         INSERT INTO audiobook_files(id,book_id,path,fingerprint,ord,duration_ms)
         VALUES(8,5,'Story/one.mp3','fingerprint',0,1000);
         INSERT INTO audiobook_chapters(book_id,idx,title,start_ms,end_ms,file_id,file_offset_ms)
         VALUES(5,0,'One',0,1000,8,0);"
    ).execute(db.write()).await.unwrap();
    db.close().await;
    let db = Db::open(dir.path()).await.unwrap();
    let row: (i64, i64, String, Option<String>) = sqlx::query_as(
        "SELECT f.id,f.book_id,c.title,f.analysis FROM audiobook_files f
         JOIN audiobook_chapters c ON c.file_id=f.id",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(row, (8, 5, "One".to_owned(), None));
}

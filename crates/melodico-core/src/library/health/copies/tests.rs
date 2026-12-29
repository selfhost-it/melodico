use super::*;
use crate::db::testing::{LIBRARY, temp_db};

#[tokio::test]
async fn copies_are_grouped_using_covering_indexes_and_only_valid_present_fingerprints() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    let mut plan = QueryBuilder::new("EXPLAIN QUERY PLAN ");
    totals_query(&mut plan);
    let rows: Vec<(i64, i64, i64, String)> =
        plan.build_query_as().fetch_all(db.read()).await.unwrap();
    println!("{rows:?}");
    assert!(
        rows.iter()
            .any(|r| r.3.contains("COVERING INDEX tracks_by_fingerprint"))
    );
    assert!(rows.iter().any(|r| r.3.contains("INDEX tracks_missing")));
    let mut conn = db.read().acquire().await.unwrap();
    for fingerprint in [
        "",
        "fp1",
        "abc:00000000000000000000000000000000",
        "1:0000",
        "1:0000000000000000000000000000000z",
    ] {
        sqlx::query("UPDATE tracks SET fingerprint=?")
            .bind(fingerprint)
            .execute(db.write())
            .await
            .unwrap();
        assert_eq!(totals(&mut conn).await.unwrap(), (0, 0));
    }
    sqlx::raw_sql(
        "UPDATE tracks SET title='Same',fingerprint='2000:0000000000000000000000000000000'||id;
         INSERT INTO folders(id,path,name,mtime) VALUES(3,'Other','Other',0);
         INSERT INTO albums(id,folder_id,title,sort_title,album_artist_id) VALUES(2,3,'Other','Other',1);
         WITH RECURSIVE n(i) AS (SELECT 3 UNION ALL SELECT i+1 FROM n WHERE i<208)
         INSERT INTO tracks(id,album_id,folder_id,path,file_size,file_mtime,fingerprint,title,sort_title,codec,container,is_lossless,is_hires,missing_since)
         SELECT i,2,3,'Other/'||i||'.flac',2000,0,'2000:0000000000000000000000000000000'||CASE WHEN i>205 THEN 2 ELSE 1 END,'Track','Track','flac','flac',1,0,CASE WHEN i=208 THEN 123 END FROM n"
    ).execute(db.write()).await.unwrap();
    assert_eq!(totals(&mut conn).await.unwrap(), (2, 207));
    drop(conn);
    let mut q = HealthQuery {
        limit: Some(1),
        cursor: None,
    };
    let first = groups(&db, &q).await.unwrap();
    assert_eq!((first.total, first.files, first.items.len()), (2, 207, 1));
    assert_eq!((first.items[0].id, first.items[0].files), (1, 204));
    q.cursor = first.next;
    let last = groups(&db, &q).await.unwrap();
    assert!(last.next.is_none());
    assert_eq!((last.items[0].id, last.items[0].files), (2, 3));
    let mut q = HealthQuery::default();
    let mut ids = Vec::new();
    for size in [50, 50, 50, 50, 4] {
        let detail = tracks(&db, 1, &q).await.unwrap();
        assert_eq!(detail.total, 204);
        assert_eq!(detail.items.len(), size);
        if ids.is_empty() {
            assert_eq!(detail.items[0].album, "Album");
            assert_eq!(detail.items[1].album, "Other");
        }
        ids.extend(detail.items.into_iter().map(|t| t.id));
        q.cursor = detail.next;
    }
    assert!(q.cursor.is_none());
    assert_eq!(ids, (1..=205).filter(|id| *id != 2).collect::<Vec<_>>());
    assert!(matches!(tracks(&db, 3, &q).await, Err(Error::NotFound)));
    assert!(matches!(tracks(&db, 208, &q).await, Err(Error::NotFound)));
}

use super::*;
use crate::db::testing::{LIBRARY, temp_db};

#[tokio::test]
async fn missing_pages_break_ties_by_id_and_use_the_partial_index() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::raw_sql(
        "WITH RECURSIVE n(i) AS (SELECT 3 UNION ALL SELECT i+1 FROM n WHERE i < 208)
         INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                             title, sort_title, codec, container, is_lossless, is_hires, missing_since)
         SELECT i, 1, 2, i || '.flac', 1, 0, 'fp', 'Track', 'Track', 'flac', 'flac', 1, 0,
                CASE WHEN i > 5 THEN 100 ELSE 200 END FROM n",
    )
    .execute(db.write())
    .await
    .unwrap();
    let mut count = QueryBuilder::new("EXPLAIN QUERY PLAN ");
    count.push(COUNT);
    assert_index(&db, count).await;
    let mut query = HealthQuery::default();
    let mut ids = Vec::new();
    for size in [100, 100, 6] {
        let mut plan = QueryBuilder::new("EXPLAIN QUERY PLAN ");
        select(&mut plan, &query).unwrap();
        assert_index(&db, plan).await;
        let page = missing(&db, &query).await.unwrap();
        assert_eq!(page.total, 206);
        assert_eq!(page.items.len(), size);
        ids.extend(page.items.into_iter().map(|t| t.id));
        query.cursor = page.next;
    }
    assert!(query.cursor.is_none());
    assert_eq!(ids, (6..=208).chain(3..=5).collect::<Vec<_>>());
}

async fn assert_index(db: &Db, mut plan: QueryBuilder<Sqlite>) {
    let rows: Vec<(i64, i64, i64, String)> =
        plan.build_query_as().fetch_all(db.read()).await.unwrap();
    println!("{rows:?}");
    assert_eq!(rows.len(), 1);
    assert!(rows[0].3.contains("INDEX tracks_missing"));
}

#[tokio::test]
async fn eligibility_tracks_the_setting_without_purging() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::query("UPDATE tracks SET missing_since = 100 WHERE id = 1")
        .execute(db.write())
        .await
        .unwrap();
    let query = HealthQuery::default();
    assert_eq!(missing(&db, &query).await.unwrap().missing_days, 365);
    for (value, days) in [("0", 0), ("17", 17), ("-1", 365), ("false", 365)] {
        sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)")
            .bind(MISSING_DAYS)
            .bind(value)
            .execute(db.write())
            .await
            .unwrap();
        let page = missing(&db, &query).await.unwrap();
        assert_eq!(page.missing_days, days);
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].missing_since, 100);
        assert_eq!(page.items[0].eligible_at, 100 + days * 86_400);
    }
}

#[test]
fn diagnostics_only_display_relative_paths() {
    for path in [
        "",
        "/music/file",
        "../file",
        "cd/../file",
        r"C:\music\file",
        "Z:/file",
        r"\\host\file",
    ] {
        assert!(!is_relative_path(path));
    }
    for path in ["01.flac", ".hidden/02.flac", "Artist/Album/CD 2/03.mp3"] {
        assert!(is_relative_path(path));
    }
}

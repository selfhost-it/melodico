use super::{Db, MIGRATOR, Migrator};

#[tokio::test]
async fn history_keeps_current_and_distinct_previous_images() {
    let dir = tempfile::tempdir().unwrap();
    let before = MIGRATOR
        .iter()
        .filter(|m| m.version < 39)
        .cloned()
        .collect();
    let db = Db::open_with(dir.path(), &Migrator::with_migrations(before))
        .await
        .unwrap();
    sqlx::raw_sql("INSERT INTO users (username,display_name) VALUES ('anna','Anna');
        INSERT INTO playlists (id,owner_id,name,cover_kind,cover_ref,cover_hash,prev_cover_kind,prev_cover_ref,prev_cover_hash) VALUES
        (1,1,'One','upload','a.jpg','a','ai','b.jpg','b'),
        (2,1,'Two','ai','c.jpg','c','collage','d.jpg','d'),
        (3,1,'Three','collage','e.jpg','e',NULL,NULL,NULL),
        (4,1,'Four','collage',NULL,NULL,'upload','f.jpg','f'),
        (5,1,'Five','ai','g.jpg','g','upload','g.jpg','g');")
        .execute(db.write()).await.unwrap();
    db.close().await;
    let db = Db::open(dir.path()).await.unwrap();
    let images: Vec<String> = sqlx::query_scalar(
        "SELECT playlist_id || source || hash FROM playlist_covers
            WHERE user_id=1 ORDER BY playlist_id,id",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    assert_eq!(images, ["1aib", "1uploada", "2aic", "4uploadf", "5aig"]);
    let active: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT c.file FROM playlists p
        LEFT JOIN playlist_covers c ON c.id=p.cover_id AND c.playlist_id=p.id
            AND p.cover_hash=c.hash AND p.cover_kind=c.source AND p.cover_ref=c.file ORDER BY p.id",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    assert_eq!(
        active,
        [
            Some("a.jpg".into()),
            Some("c.jpg".into()),
            None,
            None,
            Some("g.jpg".into())
        ]
    );
    let columns: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pragma_table_info('playlists') WHERE name LIKE 'prev_cover_%'",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(columns, 0);
}

use std::collections::BTreeSet;

use melodico_core::db::testing::temp_db;

use super::select_albums;
use crate::Scope;

#[tokio::test]
async fn each_album_in_scope_or_touched_is_loaded_once() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(
        "INSERT INTO folders (id, path, name, mtime)
         VALUES (1, 'A', 'A', 0), (2, 'AB', 'AB', 0), (3, 'A/EP', 'EP', 0), (4, 'B', 'B', 0);
         INSERT INTO albums (id, folder_id, title, sort_title)
         SELECT id, id, name, name FROM folders;",
    )
    .execute(db.write())
    .await
    .unwrap();
    // Album 1 is both in scope and touched, 4 is touched only and 5 no longer exists.
    let scope = Scope::partial(["A".to_owned()]);
    let rows = select_albums(&db, &scope, &BTreeSet::from([1, 4, 5]))
        .await
        .unwrap();
    let mut ids: Vec<_> = rows.iter().map(|album| album.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, [1, 3, 4]);
    assert!(rows.iter().all(|album| album.stamp.is_none()));

    // A removed cover revisits A alone, not A/EP.
    let scope = Scope::partial(["A/Front.png".to_owned()]);
    let rows = select_albums(&db, &scope, &BTreeSet::new()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, 1);
}

#[tokio::test]
#[ignore = "release measurement of cover selection with 8,000 synthetic albums"]
async fn time_album_selection() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(
        "WITH RECURSIVE seq(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<8000)
         INSERT INTO folders (id, path, name, mtime)
         SELECT i, 'Artist/Album' || i, 'Album' || i, 0 FROM seq;
         INSERT INTO albums (id, folder_id, title, sort_title, file_values)
         SELECT id, id, name, name, json_object('cover_stamp', 'none') FROM folders;",
    )
    .execute(db.write())
    .await
    .unwrap();
    for count in [1, 8] {
        let scope = Scope::partial((1..=count).map(|id| format!("Artist/Album{id}")));
        let touched = BTreeSet::from([1]);
        for _ in 0..5 {
            for kind in [&Scope::Full, &scope] {
                let start = std::time::Instant::now();
                let mut rows = select_albums(&db, kind, &touched).await.unwrap();
                let fetched = rows.len();
                if kind.is_full() {
                    rows.retain(|a| touched.contains(&a.id) || scope.contains(&a.dir));
                }
                println!(
                    "{count} folders, {fetched} albums fetched in {:?}",
                    start.elapsed()
                );
                assert_eq!(rows.len(), count);
                assert!(rows.iter().all(|a| a.stamp.as_deref() == Some("none")));
            }
        }
    }
}

use super::{add, list, order, remove, reorder};
use crate::radio::custom::{self, Fields};
use crate::radio::tests::db_with_stations;

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|&id| id.to_owned()).collect()
}

#[test]
fn the_ids_given_come_first_and_the_others_keep_their_order() {
    let current = ids(&["a", "b", "c", "d"]);
    assert_eq!(
        order(&current, &ids(&["c", "a"])),
        Some(ids(&["c", "a", "b", "d"]))
    );
    assert_eq!(order(&current, &[]), Some(current.clone()));
    assert_eq!(
        order(&current, &ids(&["d", "c", "b", "a"])),
        Some(ids(&["d", "c", "b", "a"]))
    );
    assert_eq!(order(&current, &ids(&["x"])), None, "not a favorite");
    assert_eq!(order(&current, &ids(&["a", "a"])), None, "twice");
}

#[tokio::test]
async fn favorites_are_added_reordered_and_removed() {
    let (_dir, db) = db_with_stations().await;
    let fields = Fields {
        name: "Mia".to_owned(),
        url: "http://mia.example/".to_owned(),
        ..Fields::default()
    };
    let mine = custom::create(&db, 1, &fields).await.unwrap();
    for id in ["b", "a", mine.id.as_str(), "a"] {
        assert!(add(&db, 1, id).await.unwrap(), "{id}");
    }
    assert!(!add(&db, 1, "missing").await.unwrap());
    let names = |list: Vec<crate::radio::Summary>| -> Vec<String> {
        list.into_iter().map(|s| s.name).collect()
    };
    let first = list(&db, 1).await.unwrap();
    assert_eq!(names(first.clone()), ["B", "A", "Mia"]);
    assert_eq!(first[1].place.as_deref(), Some("Roma"));
    assert!(first[2].custom && !first[1].custom);
    assert!(reorder(&db, 1, &ids(&[&mine.id, "a"])).await.unwrap());
    assert_eq!(names(list(&db, 1).await.unwrap()), ["Mia", "A", "B"]);
    assert!(!reorder(&db, 1, &ids(&["a", "x"])).await.unwrap());
    assert!(!reorder(&db, 2, &ids(&["a"])).await.unwrap(), "not hers");
    assert_eq!(names(list(&db, 1).await.unwrap()), ["Mia", "A", "B"]);
    remove(&db, 1, "a").await.unwrap();
    assert!(add(&db, 1, "a").await.unwrap());
    assert_eq!(names(list(&db, 1).await.unwrap()), ["Mia", "B", "A"]);
    assert_eq!(list(&db, 2).await.unwrap(), vec![]);
}

#[tokio::test]
async fn a_favorite_out_of_the_catalog_stays_but_is_not_listed() {
    let (_dir, db) = db_with_stations().await;
    add(&db, 1, "a").await.unwrap();
    add(&db, 1, "b").await.unwrap();
    sqlx::query("DELETE FROM radio_stations WHERE uuid = 'a'")
        .execute(db.write())
        .await
        .unwrap();
    let listed: Vec<String> = list(&db, 1)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(listed, ["b"]);
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM radio_favorites")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(kept, 2);
}

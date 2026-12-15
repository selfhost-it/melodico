use super::{add, recent};
use crate::radio::custom::{self, Fields};
use crate::radio::tests::db_with_stations;

#[tokio::test]
async fn the_history_lists_the_latest_starts_first() {
    let (_dir, db) = db_with_stations().await;
    sqlx::raw_sql(
        "INSERT INTO radio_history (user_id, station, started_at) VALUES
             (1, 'a', 100), (1, 'b', 300), (1, 'a', 200), (2, 'b', 400), (1, 'gone', 500);",
    )
    .execute(db.write())
    .await
    .unwrap();
    let starts = |list: Vec<super::Listen>| -> Vec<(String, i64)> {
        list.into_iter()
            .map(|l| (l.station.id, l.started_at))
            .collect()
    };
    let expected = [("b", 300), ("a", 200), ("a", 100)].map(|(id, at)| (id.to_owned(), at));
    assert_eq!(starts(recent(&db, 1, 10).await.unwrap()), expected);
    assert_eq!(starts(recent(&db, 1, 1).await.unwrap()), expected[..1]);
    let private = Fields {
        name: "Mia".to_owned(),
        url: "http://mia.example/".to_owned(),
        ..Fields::default()
    };
    let station = custom::create(&db, 2, &private).await.unwrap();
    add(&db, 2, &station.id).await.unwrap();
    add(&db, 1, &station.id).await.unwrap();
    let mine = recent(&db, 2, 10).await.unwrap();
    assert_eq!(mine[0].station.name, "Mia");
    assert!(mine[0].station.custom);
    assert_eq!(recent(&db, 1, 10).await.unwrap().len(), 3, "not published");
}

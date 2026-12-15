use super::{Fields, MAX_NAME, all, create, delete, get, new_id, publish, update, visible};
use crate::radio::tests::db_with_stations;
use crate::radio::{Source, favorites, history, logo, source};

fn fields(name: &str, url: &str) -> Fields {
    Fields {
        name: name.to_owned(),
        url: url.to_owned(),
        ..Fields::default()
    }
}

#[test]
fn the_fields_are_trimmed_and_checked() {
    let given = Fields {
        name: "  Radio Casa ".to_owned(),
        url: " http://icecast.lan:8000/live ".to_owned(),
        homepage: "https://casa.example/".to_owned(),
        logo: String::new(),
    };
    let checked = given.checked().unwrap();
    assert_eq!(checked.name, "Radio Casa");
    assert_eq!(checked.url, "http://icecast.lan:8000/live");
    let long = "x".repeat(MAX_NAME + 1);
    for wrong in [
        fields(" ", "http://a/"),
        fields(&long, "http://a/"),
        fields("A", "ftp://a/live"),
        fields("A", "live.mp3"),
        Fields {
            homepage: "javascript:alert(1)".to_owned(),
            ..fields("A", "http://a/")
        },
        Fields {
            logo: "file:///etc/passwd".to_owned(),
            ..fields("A", "http://a/")
        },
    ] {
        assert!(wrong.checked().is_err(), "{wrong:?}");
    }
}

#[test]
fn ids_look_like_those_of_radio_browser() {
    let (one, two) = (new_id(), new_id());
    assert_ne!(one, two);
    assert_eq!(one.len(), 36);
    assert_eq!(one.matches('-').count(), 4);
    assert_eq!(&one[14..15], "4");
}

#[tokio::test]
async fn a_personal_station_is_seen_by_its_owner_only_until_it_is_published() {
    let (_dir, db) = db_with_stations().await;
    let mine = create(&db, 1, &fields("Mia", "http://mia.example/live"))
        .await
        .unwrap();
    assert!(!mine.published);
    assert_eq!(visible(&db, 1).await.unwrap(), vec![mine.clone()]);
    assert_eq!(visible(&db, 2).await.unwrap(), vec![]);
    assert_eq!(visible(&db, 3).await.unwrap(), vec![], "not even the admin");
    assert_eq!(all(&db).await.unwrap(), vec![mine.clone()]);
    assert_eq!(get(&db, 2, &mine.id).await.unwrap(), None);
    assert_eq!(source(&db, 2, &mine.id).await.unwrap(), None);
    assert_eq!(logo(&db, 2, &mine.id).await.unwrap(), None);
    assert!(!favorites::add(&db, 2, &mine.id).await.unwrap());
    let expected = Some(Source {
        url: "http://mia.example/live".to_owned(),
        local: false,
        custom: true,
    });
    assert_eq!(source(&db, 1, &mine.id).await.unwrap(), expected);
    assert!(publish(&db, &mine.id, true).await.unwrap());
    assert_eq!(visible(&db, 2).await.unwrap().len(), 1);
    assert_eq!(source(&db, 2, &mine.id).await.unwrap(), expected);
    assert!(favorites::add(&db, 2, &mine.id).await.unwrap());
    assert!(publish(&db, &mine.id, false).await.unwrap());
    assert_eq!(get(&db, 2, &mine.id).await.unwrap(), None);
    assert_eq!(favorites::list(&db, 2).await.unwrap(), vec![]);
    assert!(!publish(&db, "missing", true).await.unwrap());
}

#[tokio::test]
async fn only_the_stations_of_an_admin_may_use_the_local_network() {
    let (_dir, db) = db_with_stations().await;
    let home = create(&db, 3, &fields("Casa", "http://192.168.1.2:8000/live"))
        .await
        .unwrap();
    publish(&db, &home.id, true).await.unwrap();
    let local = source(&db, 2, &home.id).await.unwrap().unwrap();
    assert!(local.local, "the exception belongs to the station");
    let user = create(&db, 1, &fields("Lan", "http://192.168.1.2:8000/live"))
        .await
        .unwrap();
    assert!(!source(&db, 1, &user.id).await.unwrap().unwrap().local);
    sqlx::query("UPDATE users SET role = 'user' WHERE id = 3")
        .execute(db.write())
        .await
        .unwrap();
    assert!(!source(&db, 3, &home.id).await.unwrap().unwrap().local);
}

#[tokio::test]
async fn only_the_owner_changes_or_deletes_a_station_and_a_change_unpublishes_it() {
    let (_dir, db) = db_with_stations().await;
    let station = create(&db, 1, &fields("Uno", "http://uno.example/"))
        .await
        .unwrap();
    publish(&db, &station.id, true).await.unwrap();
    let new = fields("Due", "http://due.example/");
    assert!(!update(&db, 2, &station.id, &new).await.unwrap());
    assert!(!update(&db, 3, &station.id, &new).await.unwrap());
    assert!(update(&db, 1, &station.id, &new).await.unwrap());
    assert_eq!(
        get(&db, 2, &station.id).await.unwrap(),
        None,
        "the admin checks it again"
    );
    let changed = get(&db, 1, &station.id).await.unwrap().unwrap();
    assert_eq!((changed.name.as_str(), changed.published), ("Due", false));
    // Its favorites and history go with it.
    favorites::add(&db, 2, &station.id).await.unwrap();
    history::add(&db, 2, &station.id).await.unwrap();
    history::add(&db, 2, "a").await.unwrap();
    assert!(!delete(&db, 2, &station.id).await.unwrap());
    assert!(delete(&db, 1, &station.id).await.unwrap());
    assert_eq!(get(&db, 1, &station.id).await.unwrap(), None);
    let left: Vec<String> = sqlx::query_scalar(
        "SELECT station FROM radio_favorites UNION ALL SELECT station FROM radio_history",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    assert_eq!(left, vec!["a".to_owned()]);
}

#[tokio::test]
async fn the_stations_of_a_deleted_user_leave_nothing_behind() {
    let (_dir, db) = db_with_stations().await;
    let station = create(&db, 1, &fields("Uno", "http://uno.example/"))
        .await
        .unwrap();
    publish(&db, &station.id, true).await.unwrap();
    favorites::add(&db, 2, &station.id).await.unwrap();
    history::add(&db, 2, &station.id).await.unwrap();
    sqlx::query("DELETE FROM users WHERE id = 1")
        .execute(db.write())
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM radio_custom_stations) + (SELECT count(*) FROM radio_favorites)
                + (SELECT count(*) FROM radio_history)",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(left, 0);
}

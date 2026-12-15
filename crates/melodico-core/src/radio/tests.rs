use super::{Source, Station, history, logo, max_streams, parse, source};
use crate::db::Db;
use crate::db::testing::temp_db;

/// Three users, 1 and 2 users and 3 an admin, and two stations of the catalog, `a` and `b`.
pub(super) const USERS_AND_STATIONS: &str = "
    INSERT INTO users (id, username, display_name, role) VALUES
        (1, 'anna', 'Anna', 'user'), (2, 'bruno', 'Bruno', 'user'), (3, 'carla', 'Carla', 'admin');
    INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, countrycode,
        country, state, language, tags, codec, bitrate, votes, clickcount, lastcheckok, place)
    VALUES ('a', 'A', 'http://a/list.pls', 'http://a/live', 'https://a/', 'http://a/f.png', 'IT',
            '', '', '', 'pop', 'MP3', 128, 0, 0, 1, 'Roma'),
           ('b', 'B', 'http://b/live', '', '', '', 'FR', '', '', '', '', 'AAC', 64, 0, 0, 1, NULL);";

/// A database with [`USERS_AND_STATIONS`].
pub(super) async fn db_with_stations() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql(USERS_AND_STATIONS)
        .execute(db.write())
        .await
        .unwrap();
    (dir, db)
}

#[test]
fn a_page_of_stations_parses() {
    let page = br#"[
        {"stationuuid": "a", "name": "\tRadio A", "url": "http://a/", "url_resolved": "http://a/s",
         "homepage": "", "favicon": "http://a/f.png", "countrycode": "IT", "country": "Italy",
         "state": "Lazio", "language": "italian", "tags": "pop,rock", "codec": "MP3",
         "bitrate": 128, "geo_lat": 41.9, "geo_long": 12.5, "votes": 3, "clickcount": 7,
         "lastcheckok": 1, "hls": 0, "changeuuid": "ignored"},
        {"stationuuid": "b", "name": null, "geo_lat": null, "bitrate": null, "hls": 1}
    ]"#;
    let stations = parse(page).unwrap();
    assert_eq!(stations.len(), 2);
    assert_eq!(stations[0].name, "\tRadio A");
    assert_eq!(stations[0].geo_long, Some(12.5));
    assert_eq!(stations[0].tags, "pop,rock");
    assert_eq!(
        stations[1],
        Station {
            uuid: "b".to_owned(),
            hls: 1,
            ..Station::default()
        }
    );
}

#[test]
fn a_page_that_is_not_a_list_of_stations_fails() {
    for page in [&b"<html>"[..], b"{}", br#"[{"stationuuid": 1}]"#] {
        let error = parse(page).unwrap_err();
        assert!(
            error.starts_with("radio-browser: invalid stations"),
            "{error}"
        );
    }
}

#[tokio::test]
async fn a_station_plays_its_resolved_url_and_its_listens_go_to_the_history() {
    let (_dir, db) = db_with_stations().await;
    let public = |url: &str| {
        Some(Source {
            url: url.to_owned(),
            local: false,
            custom: false,
        })
    };
    assert_eq!(source(&db, 1, "a").await.unwrap(), public("http://a/live"));
    // An admin plays a station of the catalog with the checks too.
    assert_eq!(source(&db, 3, "b").await.unwrap(), public("http://b/live"));
    assert_eq!(source(&db, 1, "c").await.unwrap(), None);
    assert_eq!(
        logo(&db, 1, "a").await.unwrap(),
        Some(("A".to_owned(), "http://a/f.png".to_owned()))
    );
    history::add(&db, 1, "a").await.unwrap();
    history::add(&db, 1, "a").await.unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM radio_history WHERE user_id = 1 AND station = 'a'",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(count, 2);
}

#[tokio::test]
async fn the_most_streams_come_from_the_settings() {
    let (_dir, db) = temp_db().await;
    assert_eq!(max_streams(&db, 20).await, 20);
    for (value, expected) in [("3", 3), ("0", 20), ("\"x\"", 20), ("-1", 20)] {
        sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('radio.max_streams', ?)")
            .bind(value)
            .execute(db.write())
            .await
            .unwrap();
        assert_eq!(max_streams(&db, 20).await, expected, "{value}");
    }
}

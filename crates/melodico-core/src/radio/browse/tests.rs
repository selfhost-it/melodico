use super::{Filter, find_places, overview, places, stations, surprise};
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::radio::history;

/// A user and five stations: three in Italy (two in Roma, one without a place), one in France, one
/// in Brazil that failed its last check.
const STATIONS: &str = "
    INSERT INTO users (id, username, display_name, role) VALUES (1, 'anna', 'Anna', 'user');
    INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, countrycode,
        country, state, language, tags, codec, bitrate, geo_lat, geo_long, votes, clickcount,
        lastcheckok, place)
    VALUES ('r1', 'Roma Jazz', 'http://r1/', '', '', '', 'IT', 'Italy', '', '', 'jazz', 'MP3', 128,
            41.0, 12.0, 9, 0, 1, 'Roma'),
           ('r2', 'Radio Roma', 'http://r2/', '', '', '', 'IT', 'Italy', '', '', '', 'AAC', 64,
            42.0, 13.0, 3, 0, 1, 'Roma'),
           ('i1', 'Italia Uno', 'http://i1/', '', '', '', 'IT', 'Italy', '', '', '', 'MP3', 128,
            NULL, NULL, 5, 0, 1, NULL),
           ('p1', 'Paris Jazz', 'http://p1/', '', '', '', 'FR', 'France', '', '', '', 'MP3', 128,
            48.8, 2.3, 1, 0, 1, 'Paris'),
           ('b1', 'Samba', 'http://b1/', '', '', '', 'BR', 'Brazil', '', '', '', 'MP3', 128,
            NULL, NULL, 0, 0, 0, NULL);";

async fn db() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql(STATIONS).execute(db.write()).await.unwrap();
    (dir, db)
}

fn ids(list: &[crate::radio::Summary]) -> Vec<&str> {
    list.iter().map(|s| s.id.as_str()).collect()
}

#[tokio::test]
async fn the_overview_counts_the_stations_by_continent() {
    let (_dir, db) = db().await;
    let overview = overview(&db).await.unwrap();
    assert_eq!((overview.stations, overview.countries), (5, 3));
    let continents: Vec<_> = overview
        .continents
        .iter()
        .map(|c| (c.code.as_str(), c.stations))
        .collect();
    assert_eq!(continents, [("EU", 4), ("SA", 1)]);
}

#[tokio::test]
async fn the_places_of_a_continent_come_with_their_stations_and_coordinates() {
    let (_dir, db) = db().await;
    let europe = places(&db, "EU", 10).await.unwrap();
    let names: Vec<_> = europe
        .iter()
        .map(|p| (p.countrycode.as_str(), p.place.as_deref(), p.stations))
        .collect();
    assert_eq!(
        names,
        [
            ("IT", Some("Roma"), 2),
            ("FR", Some("Paris"), 1),
            ("IT", None, 1)
        ]
    );
    assert_eq!((europe[0].lat, europe[0].long), (Some(41.5), Some(12.5)));
    assert_eq!((europe[2].lat, europe[2].long), (None, None));
    assert_eq!(places(&db, "EU", 1).await.unwrap().len(), 1);
    assert_eq!(places(&db, "OC", 10).await.unwrap(), []);
    let found = find_places(&db, "ROM", 10).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].continent, "EU");
    let italy = find_places(&db, "ital", 10).await.unwrap();
    assert_eq!(italy.len(), 2, "by the name of the country");
}

#[tokio::test]
async fn the_stations_follow_the_filter_and_the_most_voted_come_first() {
    let (_dir, db) = db().await;
    let list = |filter: Filter<'static>| {
        let db = db.clone();
        async move { stations(&db, 1, &filter, 50).await.unwrap() }
    };
    let all = list(Filter::default()).await;
    assert_eq!(ids(&all), ["r1", "i1", "r2", "p1", "b1"]);
    let roma = list(Filter {
        country: Some("IT"),
        place: Some("Roma"),
        ..Filter::default()
    })
    .await;
    assert_eq!(ids(&roma), ["r1", "r2"]);
    let italy_alone = list(Filter {
        country: Some("IT"),
        place: Some(""),
        ..Filter::default()
    })
    .await;
    assert_eq!(ids(&italy_alone), ["i1"]);
    let europe_jazz = list(Filter {
        continent: Some("EU"),
        name: Some("JAZZ"),
        ..Filter::default()
    })
    .await;
    assert_eq!(ids(&europe_jazz), ["r1", "p1"]);
    assert_eq!(europe_jazz[0].place.as_deref(), Some("Roma"));
    history::add(&db, 1, "r1").await.unwrap();
    let fresh = list(Filter {
        country: Some("IT"),
        fresh: true,
        ..Filter::default()
    })
    .await;
    assert_eq!(ids(&fresh), ["i1", "r2"]);
    assert_eq!(
        stations(&db, 1, &Filter::default(), 2).await.unwrap().len(),
        2
    );
}

#[tokio::test]
async fn a_surprise_is_a_working_station_never_heard() {
    let (_dir, db) = db().await;
    for heard in ["r1", "r2", "i1"] {
        history::add(&db, 1, heard).await.unwrap();
    }
    for _ in 0..10 {
        let surprise = surprise(&db, 1).await.unwrap().unwrap();
        assert_eq!(surprise.station.id, "p1", "b1 failed its last check");
        assert_eq!(surprise.continent.as_deref(), Some("EU"));
    }
    history::add(&db, 1, "p1").await.unwrap();
    assert_eq!(surprise(&db, 1).await.unwrap(), None);
}

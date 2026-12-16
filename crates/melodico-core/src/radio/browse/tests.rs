use super::{Filter, overview, places, stations, surprise};
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::radio::history;
use crate::radio::import::PLACE_COORDINATES;

/// A user and five stations: three in Italy (two in Roma, one without a place), one in France, one
/// in Brazil that failed its last check.
const STATIONS: &str = "
    INSERT INTO users (id, username, display_name, role) VALUES (1, 'anna', 'Anna', 'user');
    INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, countrycode,
        country, state, language, tags, codec, bitrate, geo_lat, geo_long, votes, clickcount,
        lastcheckok, place)
    VALUES ('r1', 'Roma Jazz', 'http://r1/', '', '', '', 'IT', 'Italy', '', '', 'jazz', 'MP3', 128,
            41.75, 12.25, 9, 0, 1, 'Roma'),
           ('r2', 'Radio Roma', 'http://r2/', '', '', '', 'IT', 'Italy', '', '', '', 'AAC', 64,
            42.25, 12.125, 3, 0, 1, 'Roma'),
           ('i1', 'Italia Uno', 'http://i1/', '', '', '', 'IT', 'Italy', '', '', '', 'MP3', 128,
            NULL, NULL, 5, 0, 1, NULL),
           ('p1', 'Paris Jazz', 'http://p1/', '', '', '', 'FR', 'France', '', '', '', 'MP3', 128,
            48.8, 2.3, 1, 0, 1, 'Paris'),
           ('b1', 'Samba', 'http://b1/', '', '', '', 'BR', 'Brazil', '', '', '', 'MP3', 128,
            NULL, NULL, 0, 0, 0, NULL);";

async fn db() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    add(&db, STATIONS).await;
    (dir, db)
}

/// Runs `sql`, then works out the coordinates of the places as an update of the catalog does.
async fn add(db: &Db, sql: &'static str) {
    sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
    sqlx::raw_sql(PLACE_COORDINATES)
        .execute(db.write())
        .await
        .unwrap();
}

/// The places of `continent`.
fn within(continent: &str) -> Filter<'_> {
    Filter {
        continent: Some(continent),
        ..Filter::default()
    }
}

/// The places whose name or country holds `text`.
fn named(text: &str) -> Filter<'_> {
    Filter {
        name: Some(text),
        ..Filter::default()
    }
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
async fn the_overview_gives_the_countries_of_each_continent_with_all_their_stations() {
    let (_dir, db) = db().await;
    let overview = overview(&db).await.unwrap();
    let countries: Vec<_> = overview.continents[0]
        .countries
        .iter()
        .map(|c| (c.countrycode.as_str(), c.stations, c.lat, c.long))
        .collect();
    // The station of Italy without a place counts too; the country stands where most of them are.
    assert_eq!(
        countries,
        [
            ("IT", 3, Some(42.0), Some(12.1875)),
            ("FR", 1, Some(48.8), Some(2.3))
        ]
    );
    let brazil = &overview.continents[1].countries[0];
    assert_eq!((brazil.countrycode.as_str(), brazil.stations), ("BR", 1));
    assert_eq!(
        (brazil.lat, brazil.long),
        (None, None),
        "no station with coordinates"
    );
}

#[tokio::test]
async fn the_places_of_a_continent_come_with_their_stations_and_coordinates() {
    let (_dir, db) = db().await;
    let europe = places(&db, &within("EU"), 10).await.unwrap();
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
    assert_eq!((europe[0].lat, europe[0].long), (Some(42.0), Some(12.1875)));
    // The country alone stands where most of its stations are, here in Roma.
    assert_eq!((europe[2].lat, europe[2].long), (Some(42.0), Some(12.1875)));
    let brazil = places(&db, &within("SA"), 10).await.unwrap();
    assert_eq!(
        (brazil[0].lat, brazil[0].long),
        (None, None),
        "no station with coordinates"
    );
    assert_eq!(places(&db, &within("EU"), 1).await.unwrap().len(), 1);
    assert_eq!(places(&db, &within("OC"), 10).await.unwrap(), []);
    let found = places(&db, &named("ROM"), 10).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].continent, "EU");
    let italy = places(&db, &named("ital"), 10).await.unwrap();
    assert_eq!(italy.len(), 2, "by the name of the country");
    for (place, shown) in [("Roma", Some("Roma")), ("", None)] {
        let filter = Filter {
            country: Some("IT"),
            place: Some(place),
            ..Filter::default()
        };
        let one = places(&db, &filter, 10).await.unwrap();
        assert_eq!(one.len(), 1, "{place:?}");
        assert_eq!(one[0].place.as_deref(), shown);
        assert_eq!(one[0].continent, "EU");
    }
}

#[tokio::test]
async fn the_stations_without_a_place_take_no_row_from_the_places_of_a_country() {
    let (_dir, db) = db().await;
    // Roma keeps one station, Italy alone has two.
    add(
        &db,
        "UPDATE radio_stations SET place = NULL WHERE uuid = 'r2'; DELETE FROM radio_places;",
    )
    .await;
    let italy = Filter {
        country: Some("IT"),
        ..Filter::default()
    };
    let first = places(&db, &italy, 1).await.unwrap();
    assert_eq!(first[0].place.as_deref(), Some("Roma"));
    assert_eq!(places(&db, &italy, 10).await.unwrap().len(), 2);
    // Among countries, as in the search, the most stations come first, with a place or without.
    let found = places(&db, &named("ital"), 1).await.unwrap();
    assert_eq!((found[0].place.as_deref(), found[0].stations), (None, 2));
}

/// Stations of the Netherlands with coordinates far from it, as radio-browser has some: the places
/// stay in the country.
const FAR: &str = "
    INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, countrycode,
        country, state, language, tags, codec, bitrate, geo_lat, geo_long, votes, clickcount,
        lastcheckok, place)
    VALUES ('a1', 'A1', 'http://a1/', '', '', '', 'NL', 'The Netherlands', '', '', '', '', 0,
            52.375, 4.875, 0, 0, 1, 'Amsterdam'),
           ('a2', 'A2', 'http://a2/', '', '', '', 'NL', 'The Netherlands', '', '', '', '', 0,
            52.125, 5.125, 0, 0, 1, 'Amsterdam'),
           ('a3', 'A3', 'http://a3/', '', '', '', 'NL', 'The Netherlands', '', '', '', '', 0,
            10.0, -39.0, 0, 0, 1, 'Amsterdam'),
           ('n1', 'N1', 'http://n1/', '', '', '', 'NL', 'The Netherlands', '', '', '', '', 0,
            -10.0, -39.0, 0, 0, 1, NULL),
           ('n2', 'N2', 'http://n2/', '', '', '', 'NL', 'The Netherlands', '', '', '', '', 0,
            55.0, -2.0, 0, 0, 1, NULL),
           ('n3', 'N3', 'http://n3/', '', '', '', 'NL', 'The Netherlands', '', '', '', '', 0,
            NULL, NULL, 0, 0, 1, NULL);";

#[tokio::test]
async fn stations_far_away_leave_the_places_in_their_country() {
    let (_dir, db) = db().await;
    add(&db, FAR).await;
    let at = |list: &[super::Place], place: Option<&str>| {
        let p = list
            .iter()
            .find(|p| p.countrycode == "NL" && p.place.as_deref() == place)
            .unwrap();
        (p.lat.unwrap(), p.long.unwrap(), p.stations)
    };
    let europe = places(&db, &within("EU"), 10).await.unwrap();
    assert_eq!(at(&europe, Some("Amsterdam")), (52.25, 5.0, 3));
    assert_eq!(
        at(&europe, None),
        (52.25, 5.0, 3),
        "the cell of most stations of the country"
    );
    let found = places(&db, &named("netherlands"), 10).await.unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(at(&found, None), (52.25, 5.0, 3));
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

use super::Import;
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::radio::Station;

fn station(uuid: &str, country: &str, state: &str, at: Option<(f64, f64)>) -> Station {
    Station {
        uuid: uuid.to_owned(),
        name: format!(" Radio {uuid} "),
        url: format!("http://radio.example/{uuid}"),
        countrycode: country.to_lowercase(),
        country: country.to_owned(),
        state: state.to_owned(),
        geo_lat: at.map(|(lat, _)| lat),
        geo_long: at.map(|(_, long)| long),
        lastcheckok: 1,
        ..Station::default()
    }
}

/// The stations of the catalog, as readers see them: uuid and place, by uuid.
async fn catalog(db: &Db) -> Vec<(String, Option<String>)> {
    sqlx::query_as("SELECT uuid, place FROM radio_stations ORDER BY uuid")
        .fetch_all(db.read())
        .await
        .unwrap()
}

async fn import(db: &Db, stations: &[Station]) -> u64 {
    let mut import = Import::begin(db).await.unwrap();
    import.add(stations).await.unwrap();
    import.finish().await.unwrap()
}

#[tokio::test]
async fn readers_see_the_old_catalog_until_the_new_one_is_complete() {
    let (_dir, db) = temp_db().await;
    assert_eq!(import(&db, &[station("a", "IT", "Lazio", None)]).await, 1);
    let mut update = Import::begin(&db).await.unwrap();
    update
        .add(&[station("b", "IT", "", None), station("c", "IT", "", None)])
        .await
        .unwrap();
    assert_eq!(
        catalog(&db).await,
        [("a".to_owned(), Some("Lazio".to_owned()))]
    );
    assert_eq!(update.finish().await.unwrap(), 2);
    assert_eq!(
        catalog(&db).await,
        [("b".to_owned(), None), ("c".to_owned(), None)]
    );
    // The index comes back with the table; the new table is gone.
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE name LIKE 'radio_stations%' ORDER BY name",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    assert_eq!(tables, ["radio_stations", "radio_stations_place"]);
}

#[tokio::test]
async fn an_update_places_its_places_on_the_map() {
    let (_dir, db) = temp_db().await;
    import(&db, &[station("a", "IT", "Lazio", Some((41.75, 12.25)))]).await;
    import(
        &db,
        &[
            station("b", "IT", "Lazio", Some((41.75, 12.25))),
            station("c", "IT", "Lazio", Some((42.25, 12.125))),
            station("d", "IT", "Lazio", Some((10.0, -39.0))),
            station("e", "FR", "", None),
        ],
    )
    .await;
    let places: Vec<(String, Option<String>, f64, f64)> =
        sqlx::query_as("SELECT countrycode, place, lat, long FROM radio_places ORDER BY place")
            .fetch_all(db.read())
            .await
            .unwrap();
    // The cell of most stations wins; France has no coordinates, so no place on the map.
    assert_eq!(
        places,
        [
            ("IT".to_owned(), None, 42.0, 12.1875),
            ("IT".to_owned(), Some("Lazio".to_owned()), 42.0, 12.1875)
        ]
    );
}

#[tokio::test]
async fn an_aborted_update_leaves_the_catalog_as_it_was() {
    let (_dir, db) = temp_db().await;
    import(&db, &[station("a", "IT", "", None)]).await;
    let mut update = Import::begin(&db).await.unwrap();
    update.add(&[station("b", "IT", "", None)]).await.unwrap();
    update.abort().await;
    assert_eq!(catalog(&db).await, [("a".to_owned(), None)]);
    // An update interrupted by a restart leaves its table: the next one starts afresh.
    let mut update = Import::begin(&db).await.unwrap();
    update.add(&[station("c", "IT", "", None)]).await.unwrap();
    drop(update);
    assert_eq!(import(&db, &[station("d", "IT", "", None)]).await, 1);
    assert_eq!(catalog(&db).await, [("d".to_owned(), None)]);
}

#[tokio::test]
async fn a_failed_swap_leaves_the_catalog_as_it_was() {
    let (_dir, db) = temp_db().await;
    import(&db, &[station("a", "IT", "", None)]).await;
    // An index with the name the swap gives to its own makes the swap fail.
    sqlx::query("DROP INDEX radio_stations_place")
        .execute(db.write())
        .await
        .unwrap();
    for statement in [
        "CREATE TABLE other (x)",
        "CREATE INDEX radio_stations_place ON other (x)",
    ] {
        sqlx::query(statement).execute(db.write()).await.unwrap();
    }
    let mut update = Import::begin(&db).await.unwrap();
    update.add(&[station("b", "IT", "", None)]).await.unwrap();
    assert!(update.finish().await.is_err());
    assert_eq!(catalog(&db).await, [("a".to_owned(), None)]);
    let new: Option<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE name = 'radio_stations_new'")
            .fetch_optional(db.read())
            .await
            .unwrap();
    assert_eq!(new, None);
}

#[tokio::test]
async fn hls_broken_and_incomplete_stations_are_skipped() {
    let (_dir, db) = temp_db().await;
    let hls = Station {
        hls: 1,
        ..station("hls", "IT", "", None)
    };
    let broken = Station {
        lastcheckok: 0,
        ..station("broken", "IT", "", None)
    };
    let no_url = Station {
        url: String::new(),
        ..station("no-url", "IT", "", None)
    };
    let no_id = station("", "IT", "", None);
    let mut update = Import::begin(&db).await.unwrap();
    let good = station("good", "IT", "", None);
    update
        .add(&[hls, broken, no_url, no_id, good.clone(), good])
        .await
        .unwrap();
    assert_eq!((update.stations(), update.skipped()), (1, 4));
    update.finish().await.unwrap();
    let row: (String, String, String) =
        sqlx::query_as("SELECT name, countrycode, country FROM radio_stations")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(
        row,
        ("Radio good".to_owned(), "IT".to_owned(), "IT".to_owned())
    );
}

#[tokio::test]
async fn stations_without_a_state_take_the_place_of_their_neighbours() {
    let (_dir, db) = temp_db().await;
    import(
        &db,
        &[
            station("1", "Italy", "lombardia", Some((45.46, 9.19))),
            station("2", "Italy", "Lombardia", Some((45.6, 9.3))),
            station("3", "Italy", "Piemonte", Some((45.3, 8.9))),
            // No state, near the three above: the most common place.
            station("4", "Italy", "", Some((45.5, 9.0))),
            // No state, no coordinates: in its country.
            station("5", "Italy", "", None),
            // Same cell, another country.
            station("6", "Switzerland", "", Some((45.5, 9.0))),
            // Coordinates out of range count as none.
            station("7", "Italy", "", Some((145.5, 9.0))),
        ],
    )
    .await;
    let places: Vec<Option<String>> = catalog(&db).await.into_iter().map(|(_, p)| p).collect();
    let lombardia = Some("Lombardia".to_owned());
    assert_eq!(
        places,
        [
            lombardia.clone(),
            lombardia.clone(),
            Some("Piemonte".to_owned()),
            lombardia,
            None,
            None,
            None
        ]
    );
}

#[tokio::test]
async fn the_new_table_has_the_columns_of_the_migration() {
    let (_dir, db) = temp_db().await;
    let columns = |table: &'static str| {
        sqlx::query_as::<_, (String, String, bool, bool)>(
            "SELECT name, type, \"notnull\", pk FROM pragma_table_info(?) ORDER BY cid",
        )
        .bind(table)
        .fetch_all(db.read())
    };
    let migrated = columns("radio_stations").await.unwrap();
    let update = Import::begin(&db).await.unwrap();
    assert_eq!(columns("radio_stations_new").await.unwrap(), migrated);
    assert_eq!(migrated.len(), 19);
    let strict: Vec<bool> = sqlx::query_scalar(
        "SELECT strict FROM pragma_table_list WHERE name LIKE 'radio_stations%' ORDER BY name",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    assert_eq!(strict, [true, true]);
    update.abort().await;
}

#[tokio::test]
async fn every_country_code_has_a_continent() {
    let (_dir, db) = temp_db().await;
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT continent, count(*) FROM radio_countries GROUP BY continent ORDER BY continent",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    let total: i64 = rows.iter().map(|(_, n)| n).sum();
    assert_eq!(total, 250, "249 ISO 3166-1 codes and XK");
    let italy: String =
        sqlx::query_scalar("SELECT continent FROM radio_countries WHERE countrycode = 'IT'")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(italy, "EU");
}

#[tokio::test]
async fn cancelled_swaps_keep_the_published_table_even_when_waiting_on_the_writer() {
    use tokio_util::sync::CancellationToken;
    let (_dir, db) = temp_db().await;
    import(&db, &[station("old", "IT", "", None)]).await;
    let previous = catalog(&db).await;
    for while_waiting in [true, false] {
        let mut candidate = Import::begin(&db).await.unwrap();
        candidate
            .add(&[station("new", "IT", "", None)])
            .await
            .unwrap();
        let writer = db.begin_write().await.unwrap();
        let token = CancellationToken::new();
        let finish = candidate.finish_with(&token, async {
            assert!(!while_waiting);
            token.cancel();
            Ok(())
        });
        let mut finish = std::pin::pin!(finish);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(10), &mut finish)
                .await
                .is_err()
        );
        if while_waiting {
            token.cancel();
        }
        writer.rollback().await.unwrap();
        assert_eq!(finish.await.unwrap_err(), "cancelled");
        assert_eq!(catalog(&db).await, previous);
    }
}

//! The catalog as the radio page browses it.

mod common;

use common::TestApp;
use serde_json::Value;

async fn stations(app: &TestApp) {
    sqlx::raw_sql(
        "INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, \
         countrycode, country, state, language, tags, codec, bitrate, geo_lat, geo_long, votes, \
         clickcount, lastcheckok, place) VALUES \
         ('r1', 'Roma Jazz', 'http://r1/', '', '', '', 'IT', 'Italy', '', '', 'jazz', 'MP3', 128, \
          41.9, 12.5, 9, 0, 1, 'Roma'), \
         ('p1', 'Paris Pop', 'http://p1/', '', '', '', 'FR', 'France', '', '', 'pop', 'MP3', 128, \
          48.8, 2.3, 1, 0, 1, 'Paris'); \
         INSERT INTO radio_places (countrycode, place, lat, long) VALUES \
         ('IT', 'Roma', 41.9, 12.5), ('FR', 'Paris', 48.8, 2.3)",
    )
    .execute(app.db.write())
    .await
    .unwrap();
}

#[tokio::test]
async fn the_radio_page_browses_the_catalog() {
    let app = TestApp::start().await;
    stations(&app).await;
    let (_, user) = app.user("listener", "user").await;
    let get = |path: &str| {
        let request = user.get(format!("{}/api/radio/{path}", app.base));
        async move {
            let response = request.send().await.unwrap();
            assert_eq!(response.status(), 200);
            response.json::<Value>().await.unwrap()
        }
    };
    let overview = get("overview").await;
    assert_eq!(overview["stations"], 2);
    assert_eq!(overview["countries"], 2);
    assert_eq!(overview["continents"][0]["code"], "EU");
    let france = &overview["continents"][0]["countries"][0];
    assert_eq!(
        (&france["countrycode"], &france["stations"]),
        (&"FR".into(), &1.into())
    );
    let places = get("places?continent=EU").await;
    assert_eq!(places.as_array().unwrap().len(), 2);
    assert_eq!(places[0]["place"], "Paris");
    assert_eq!(places[0]["lat"], 48.8);
    let one = get("places?country=IT&place=Roma").await;
    assert_eq!(one.as_array().unwrap().len(), 1);
    assert_eq!(one[0]["continent"], "EU");
    let roma = get("stations?country=IT&place=Roma&fresh=true").await;
    assert_eq!(roma[0]["name"], "Roma Jazz");
    assert_eq!(roma[0]["custom"], false);
    let found = get("search?q=pari").await;
    assert_eq!(found["places"][0]["place"], "Paris");
    assert_eq!(found["stations"][0]["id"], "p1");
    let none = get("search?q=%20").await;
    assert_eq!(none["stations"].as_array().unwrap().len(), 0);
    let surprise = get("surprise").await;
    assert_eq!(surprise["continent"], "EU");
    app.stop().await;
}

#[tokio::test]
async fn a_surprise_after_every_station_is_a_404_and_the_radio_library_is_needed() {
    let app = TestApp::start().await;
    let (id, user) = app.user("listener", "user").await;
    let url = format!("{}/api/radio/surprise", app.base);
    let empty = user.get(&url).send().await.unwrap();
    assert_eq!(empty.status(), 404);
    sqlx::query("UPDATE users SET lib_radio = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    for path in [
        "overview",
        "places?continent=EU",
        "stations",
        "search?q=a",
        "surprise",
    ] {
        let response = user
            .get(format!("{}/api/radio/{path}", app.base))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403, "{path}");
    }
    app.stop().await;
}

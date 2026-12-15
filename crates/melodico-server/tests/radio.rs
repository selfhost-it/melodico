//! The radio for the listeners.

mod common;

use common::TestApp;

async fn station(app: &TestApp, uuid: &str, name: &str, favicon: &str) {
    sqlx::query(
        "INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, \
         countrycode, country, state, language, tags, codec, bitrate, votes, clickcount, \
         lastcheckok) VALUES (?, ?, 'http://radio.example/', '', '', ?, 'IT', 'Italy', '', '', \
         '', 'MP3', 128, 0, 0, 1)",
    )
    .bind(uuid)
    .bind(name)
    .bind(favicon)
    .execute(app.db.write())
    .await
    .unwrap();
}

#[tokio::test]
async fn a_station_without_a_logo_or_on_a_private_address_gets_its_initials() {
    let app = TestApp::start().await;
    station(&app, "a", "Radio Uno", "").await;
    station(&app, "b", "Jazz Milano", "http://127.0.0.1:9/logo.png").await;
    let (_, user) = app.user("listener", "user").await;
    for (id, initials) in [("a", ">RU<"), ("b", ">JM<")] {
        let response = user
            .get(format!("{}/api/radio/stations/{id}/logo", app.base))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "image/svg+xml");
        assert_eq!(response.headers()["cache-control"], "private, max-age=3600");
        let svg = response.text().await.unwrap();
        assert!(svg.starts_with("<svg") && svg.contains(initials), "{svg}");
    }
    app.stop().await;
}

#[tokio::test]
async fn a_logo_needs_the_radio_library_and_a_known_station() {
    let app = TestApp::start().await;
    station(&app, "a", "Radio Uno", "").await;
    let url = |id: &str| format!("{}/api/radio/stations/{id}/logo", app.base);
    let anonymous = app.client.get(url("a")).send().await.unwrap();
    assert_eq!(anonymous.status(), 401);
    let (id, user) = app.user("listener", "user").await;
    let unknown = user.get(url("missing")).send().await.unwrap();
    assert_eq!(unknown.status(), 404);
    sqlx::query("UPDATE users SET lib_radio = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let without_radio = user.get(url("a")).send().await.unwrap();
    assert_eq!(without_radio.status(), 403);
    app.stop().await;
}

//! Favorites, ratings and plays of the apps on `/rest`: they are those of the web app,
//! a listener plays but changes nothing, and `getNowPlaying` shows one's own devices, or all of
//! them to an admin.

mod common;

use common::subsonic::{app_of, call};
use common::{TestApp, library};
use melodico_core::events::Audience;
use serde_json::{Value, json};

/// The answer of `method` with `query` for the app of `params`, which must be ok.
async fn ok(app: &TestApp, params: &str, method: &str, query: &str) -> Value {
    let answer = call(app, method, &format!("{params}&{query}")).await;
    assert_eq!(answer["status"], "ok", "{method} {query}: {answer}");
    answer
}

/// The error code of `method` with `query` for the app of `params`.
async fn code(app: &TestApp, params: &str, method: &str, query: &str) -> Value {
    let answer = call(app, method, &format!("{params}&{query}")).await;
    answer["error"]["code"].clone()
}

/// The first track of album 1, "So What", as the web app shows it to `client`.
async fn so_what(app: &TestApp, client: &reqwest::Client) -> Value {
    let response = client.get(app.url("/api/albums/1")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let page: Value = response.json().await.unwrap();
    page["discs"][0]["tracks"][0].clone()
}

#[tokio::test]
async fn favorites_and_ratings_are_those_of_the_web_app() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (giulia_id, web) = app.user("giulia", "user").await;
    let (_, key) = app.app_key(&web).await;
    let giulia = format!("v=1.16.1&c=Symfonium&apiKey={key}");
    let mut events = app.events.subscribe();

    ok(&app, &giulia, "star", "id=tr-1&albumId=al-2&artistId=ar-1").await;
    ok(&app, &giulia, "setRating", "id=tr-1&rating=4").await;
    let track = so_what(&app, &web).await;
    assert_eq!(
        (&track["favorite"], &track["rating"]),
        (&json!(true), &json!(4))
    );
    let event = events.try_recv().unwrap();
    assert_eq!(
        (event.name, event.audience),
        ("userdata.changed", Audience::User(giulia_id)),
        "the open views of the web app hear of it"
    );
    assert_eq!(
        serde_json::from_str::<Value>(&event.data).unwrap(),
        json!({ "kind": "track", "id": 1, "favorite": true })
    );
    let starred = ok(&app, &giulia, "getStarred2", "").await["starred2"].clone();
    let count = |kind: &str| starred[kind].as_array().map_or(0, Vec::len);
    assert_eq!((count("song"), count("album"), count("artist")), (1, 1, 1));

    // The web app changes it, the app reads it.
    let rated = web
        .put(app.url("/api/ratings/album/2"))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "rating": 5 }))
        .send()
        .await
        .unwrap();
    assert_eq!(rated.status(), 204);
    let album = ok(&app, &giulia, "getAlbum", "id=al-2").await;
    assert_eq!(album["album"]["userRating"], 5);

    ok(
        &app,
        &giulia,
        "unstar",
        "id=tr-1&albumId=al-2&artistId=ar-1",
    )
    .await;
    ok(&app, &giulia, "setRating", "id=tr-1&rating=0").await;
    let track = so_what(&app, &web).await;
    assert_eq!(
        (&track["favorite"], &track["rating"]),
        (&json!(false), &Value::Null)
    );
    app.stop().await;
}

#[tokio::test]
async fn a_listener_plays_but_changes_nothing() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (ivo_id, ivo) = app_of(&app, "ivo", "listener").await;
    for (method, query) in [
        ("star", "id=tr-1"),
        ("unstar", "id=tr-1"),
        ("setRating", "id=tr-1&rating=3"),
    ] {
        assert_eq!(code(&app, &ivo, method, query).await, 50, "{method}");
    }
    ok(&app, &ivo, "scrobble", "id=tr-1&time=1700000000000").await;
    let plays: i64 = sqlx::query_scalar("SELECT count(*) FROM plays WHERE user_id = ?")
        .bind(ivo_id)
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(plays, 1);
    app.stop().await;
}

#[tokio::test]
async fn a_wrong_request_is_refused() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, giulia) = app_of(&app, "giulia", "user").await;
    for (method, query, expected) in [
        ("star", "", 10),
        ("star", "id=pl-1", 70),
        ("star", "id=tr-99", 70),
        ("star", "id=tr-4", 70),
        ("setRating", "id=tr-1", 10),
        ("setRating", "rating=3", 10),
        ("setRating", "id=tr-1&rating=6", 0),
        ("setRating", "id=tr-1&rating=x", 0),
        ("scrobble", "", 10),
        ("scrobble", "id=al-1", 70),
        ("scrobble", "id=tr-99", 70),
        ("scrobble", "id=tr-1&time=x", 0),
        ("scrobble", "id=tr-99&submission=false", 70),
    ] {
        assert_eq!(
            code(&app, &giulia, method, query).await,
            expected,
            "{method} {query}"
        );
    }
    app.stop().await;
}

#[tokio::test]
async fn a_scrobble_counts_once_as_a_play_of_the_web_app() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, giulia) = app_of(&app, "giulia", "user").await;
    let query = "id=tr-1&time=1700000000000&id=tr-3&time=1700000600000";
    ok(&app, &giulia, "scrobble", query).await;
    ok(&app, &giulia, "scrobble", query).await;
    ok(&app, &giulia, "scrobble", "id=tr-1").await;
    let song = ok(&app, &giulia, "getSong", "id=tr-1").await["song"].clone();
    assert_eq!(
        song["playCount"], 2,
        "the same play sent again counts once: {song}"
    );
    let rows: Vec<(i64, i64, String, Option<String>)> = sqlx::query_as(
        "SELECT track_id, played_at, source, client FROM plays ORDER BY played_at LIMIT 2",
    )
    .fetch_all(app.db.read())
    .await
    .unwrap();
    let app_play = |track, at| {
        (
            track,
            at,
            "subsonic".to_owned(),
            Some("Symfonium".to_owned()),
        )
    };
    assert_eq!(
        rows,
        [app_play(1, 1_700_000_000), app_play(3, 1_700_000_600)]
    );
    app.stop().await;
}

#[tokio::test]
async fn the_name_of_an_app_is_cut_to_100_characters() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, giulia) = app_of(&app, "giulia", "user").await;
    let long = giulia.replace("c=Symfonium", &format!("c={}", "x".repeat(5000)));
    ok(&app, &long, "scrobble", "id=tr-1&submission=false").await;
    let found = now_playing(&app, &long).await;
    assert_eq!(found[0].2, "x".repeat(100));
    app.stop().await;
}

/// The songs of `getNowPlaying` for the app of `params`, with their user and player.
async fn now_playing(app: &TestApp, params: &str) -> Vec<(String, String, String)> {
    let found = ok(app, params, "getNowPlaying", "").await;
    let list = found["nowPlaying"]["entry"].as_array().unwrap().clone();
    list.iter()
        .map(|e| {
            assert_eq!(e["minutesAgo"], 0);
            assert!(e["playerId"].as_i64().unwrap() > 0);
            let text = |name: &str| e[name].as_str().unwrap().to_owned();
            (text("id"), text("username"), text("playerName"))
        })
        .collect()
}

#[tokio::test]
async fn now_playing_shows_one_s_own_devices_and_every_device_to_an_admin() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, admin) = app_of(&app, "anna", "admin").await;
    let (_, giulia) = app_of(&app, "giulia", "user").await;
    let (_, marco) = app_of(&app, "marco", "listener").await;
    ok(&app, &giulia, "scrobble", "id=tr-1&submission=false").await;
    ok(&app, &giulia, "scrobble", "id=tr-2&submission=false").await;
    ok(&app, &marco, "scrobble", "id=tr-3&submission=false").await;
    let entry = |id: &str, user: &str| (id.to_owned(), user.to_owned(), "Symfonium".to_owned());
    assert_eq!(
        now_playing(&app, &giulia).await,
        [entry("tr-2", "giulia")],
        "one entry per key, the last song"
    );
    assert_eq!(now_playing(&app, &marco).await, [entry("tr-3", "marco")]);
    assert_eq!(
        now_playing(&app, &admin).await,
        [entry("tr-2", "giulia"), entry("tr-3", "marco")]
    );
    let plays: i64 = sqlx::query_scalar("SELECT count(*) FROM plays")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(plays, 0, "playing now is not a play");
    app.stop().await;
}

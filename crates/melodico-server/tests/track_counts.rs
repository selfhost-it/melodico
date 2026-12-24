//! Track totals and filtered lists.
mod common;
#[path = "track_counts/timing.rs"]
mod timing;

use common::{TestApp, library};
use serde_json::{Value, json};

async fn get(app: &TestApp, client: &reqwest::Client, path: &str) -> Value {
    let reply = client.get(app.url(path)).send().await.unwrap();
    assert_eq!(reply.status(), 200, "{path}");
    reply.json().await.unwrap()
}

#[tokio::test]
async fn counts_match_the_tracks_of_the_signed_in_user_including_empty_results() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (anna, one) = app.user("ana", "user").await;
    let (bruno, two) = app.user("bru", "listener").await;
    library::rate(&app.db, anna, "track", 1, 4).await;
    library::rate(&app.db, anna, "album", 2, 5).await;
    library::favor(&app.db, anna, "track", 3).await;
    library::favor(&app.db, anna, "artist", 2).await;
    library::play(&app.db, bruno, 2, 1000).await;
    // The scan has removed track 4. Personal data may outlive it.
    library::favor(&app.db, anna, "track", 4).await;
    library::rate(&app.db, anna, "track", 4, 5).await;
    for (user, id) in [(anna, 1), (bruno, 2), (bruno, 4)] {
        sqlx::query("INSERT INTO disabled_tracks (user_id, track_id) VALUES (?, ?)")
            .bind(user)
            .bind(id)
            .execute(app.db.write())
            .await
            .unwrap();
    }
    sqlx::query("UPDATE tracks SET year = 1960 WHERE id = 1")
        .execute(app.db.write())
        .await
        .unwrap();

    for client in [&one, &two] {
        for scope in [
            "",
            "year_from=1960&year_to=1965",
            "genre=1",
            "genre=2&quality=lossy",
            "quality=hires",
            "quality=lossless&year_to=1959",
            "genre=1&year_from=1966",
            "folder=Miles%20Davis",
            "genre=1&quality=lossless&year_from=1959&year_to=1960",
        ] {
            for status in [
                "",
                "favorites=true",
                "min_rating=1",
                "min_rating=5",
                "disabled=true",
                "unplayed=true",
                "disabled=true&unplayed=true&min_rating=3",
            ] {
                let query = format!("{scope}&{status}");
                let list = get(&app, client, &format!("/api/tracks?{query}")).await;
                let actual = list["items"].as_array().unwrap().len();
                assert_eq!(list["total"], actual, "{query}");
                let count = get(&app, client, &format!("/api/tracks/count?{query}")).await;
                assert_eq!(count, json!({"total":actual}), "{query}");
            }
        }
    }

    for (client, filter, total) in [
        (&one, "favorites=true", 1),
        (&two, "favorites=true", 0),
        (&two, "disabled=true", 1),
        (&one, "min_rating=5", 0),
        (&one, "unplayed=true", 3),
        (&two, "unplayed=true", 2),
        (&one, "genre=1&year_from=1960", 2),
        (&one, "quality=lossless&year_to=1959", 1),
    ] {
        let count = get(&app, client, &format!("/api/tracks/count?{filter}")).await;
        assert_eq!(count["total"], total, "{filter}");
    }
    let first = get(&app, &one, "/api/tracks?limit=1").await;
    let cursor = first["next"].as_str().unwrap();
    let next = get(&app, &one, &format!("/api/tracks?limit=1&cursor={cursor}")).await;
    assert_eq!(next["total"], 3);
    let count = get(
        &app,
        &one,
        &format!("/api/tracks/count?limit=1&cursor={cursor}"),
    )
    .await;
    assert_eq!(count["total"], 3);
    assert_ne!(next["items"][0]["id"], first["items"][0]["id"]);
    assert_eq!(first["items"][0]["artists"][0]["name"], "Miles Davis");
    assert_eq!(first["items"][0]["genres"][0]["name"], "Jazz");
    for path in ["/api/tracks", "/api/tracks/count"] {
        let reply = one
            .get(app.url(&format!("{path}?min_rating=0")))
            .send()
            .await
            .unwrap();
        assert_eq!(reply.status(), 422);
    }
    app.stop().await;
}

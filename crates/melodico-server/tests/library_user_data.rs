//! Ratings, favorites and disabled tracks: what each role may change, the average of the
//! ratings of the tracks of an album, and the event to the open views of the user.

mod common;

use common::TestApp;
use common::library::load;
use melodico_core::events::Audience;
use serde_json::{Value, json};

/// Sends `method` `path` with `body` from `client`: the status and the error code, if any.
async fn send(
    app: &TestApp,
    client: &reqwest::Client,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
) -> (u16, Option<String>) {
    let mut request = client
        .request(method, app.url(path))
        .header("sec-fetch-site", "same-origin");
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    let body: Option<Value> = response.json().await.ok();
    let code = body.and_then(|b| b["error"]["code"].as_str().map(str::to_owned));
    (status, code)
}

async fn album(app: &TestApp, client: &reqwest::Client) -> Value {
    let response = client.get(app.url("/api/albums/1")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

#[tokio::test]
async fn a_listener_changes_nothing_and_the_other_roles_change_their_own_data() {
    use reqwest::Method as M;
    let app = TestApp::start().await;
    load(&app.db).await;
    for role in ["admin", "user", "listener"] {
        let (_, client) = app.user(&format!("{role}-1"), role).await;
        let changes = [
            (M::PUT, "/api/ratings/track/1", Some(json!({ "rating": 4 }))),
            (M::PUT, "/api/ratings/album/1", Some(json!({ "rating": 2 }))),
            (M::PUT, "/api/favorites/artist/1", None),
            (M::PUT, "/api/disabled-tracks/2", None),
        ];
        for (method, path, body) in changes {
            let outcome = send(&app, &client, method, path, body).await;
            let expected = if role == "listener" {
                (403, Some("listener_readonly".to_owned()))
            } else {
                (204, None)
            };
            assert_eq!(outcome, expected, "{role} {path}");
        }
        let page = album(&app, &client).await;
        let tracks = &page["discs"][0]["tracks"];
        let mine = (
            page["rating"].as_i64(),
            tracks[0]["rating"].as_i64(),
            tracks[1]["disabled"].as_bool(),
        );
        if role == "listener" {
            assert_eq!(mine, (None, None, Some(false)), "nothing of the others");
        } else {
            assert_eq!(mine, (Some(2), Some(4), Some(true)), "{role}");
        }
        let undo = [
            (
                M::PUT,
                "/api/ratings/track/1",
                Some(json!({ "rating": null })),
            ),
            (M::DELETE, "/api/favorites/artist/1", None),
            (M::DELETE, "/api/disabled-tracks/2", None),
        ];
        for (method, path, body) in undo {
            let (status, _) = send(&app, &client, method, path, body).await;
            assert_eq!(status, if role == "listener" { 403 } else { 204 });
        }
        let page = album(&app, &client).await;
        let tracks = &page["discs"][0]["tracks"];
        assert_eq!(tracks[0]["rating"], Value::Null);
        assert_eq!(tracks[1]["disabled"], false);
    }
    app.stop().await;
}

#[tokio::test]
async fn the_average_of_the_tracks_stays_apart_from_the_rating_of_the_album() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    let (_, marco) = app.user("marco", "user").await;
    let rate = |client: &reqwest::Client, path: &str, rating: Value| {
        let (app, client, path) = (&app, client.clone(), path.to_owned());
        async move {
            let body = Some(json!({ "rating": rating }));
            send(app, &client, reqwest::Method::PUT, &path, body).await
        }
    };
    assert_eq!(rate(&anna, "/api/ratings/track/1", json!(5)).await.0, 204);
    assert_eq!(rate(&anna, "/api/ratings/track/2", json!(2)).await.0, 204);
    assert_eq!(rate(&anna, "/api/ratings/album/1", json!(4)).await.0, 204);
    assert_eq!(rate(&marco, "/api/ratings/track/2", json!(1)).await.0, 204);
    let page = album(&app, &anna).await;
    let average = |page: &Value| {
        (
            page["rating"].as_i64(),
            page["rated_count"].as_i64(),
            page["track_rating"].as_f64(),
        )
    };
    assert_eq!(average(&page), (Some(4), Some(2), Some(3.5)));
    assert_eq!(rate(&anna, "/api/ratings/track/2", json!(3)).await.0, 204);
    assert_eq!(
        average(&album(&app, &anna).await),
        (Some(4), Some(2), Some(4.0))
    );
    assert_eq!(
        rate(&anna, "/api/ratings/track/2", Value::Null).await.0,
        204
    );
    assert_eq!(
        average(&album(&app, &anna).await),
        (Some(4), Some(1), Some(5.0))
    );
    assert_eq!(
        rate(&anna, "/api/ratings/album/1", Value::Null).await.0,
        204
    );
    assert_eq!(
        average(&album(&app, &anna).await),
        (None, Some(1), Some(5.0))
    );
    assert_eq!(
        average(&album(&app, &marco).await),
        (None, Some(1), Some(1.0))
    );
    app.stop().await;
}

#[tokio::test]
async fn a_change_tells_the_open_views_of_the_user() {
    use reqwest::Method as M;
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna_id, anna) = app.user("anna", "user").await;
    let mut events = app.events.subscribe();
    let changes = [
        (
            M::PUT,
            "/api/ratings/artist/2",
            Some(json!({ "rating": 5 })),
            json!({ "kind": "artist", "id": 2, "rating": 5 }),
        ),
        (
            M::PUT,
            "/api/favorites/album/2",
            None,
            json!({ "kind": "album", "id": 2, "favorite": true }),
        ),
        (
            M::DELETE,
            "/api/favorites/album/2",
            None,
            json!({ "kind": "album", "id": 2, "favorite": false }),
        ),
        (
            M::PUT,
            "/api/disabled-tracks/3",
            None,
            json!({ "kind": "track", "id": 3, "disabled": true }),
        ),
    ];
    for (method, path, body, data) in changes {
        assert_eq!(send(&app, &anna, method, path, body).await.0, 204, "{path}");
        let event = events.try_recv().unwrap();
        assert_eq!(
            (event.name, event.audience),
            ("userdata.changed", Audience::User(anna_id))
        );
        assert_eq!(
            serde_json::from_str::<Value>(&event.data).unwrap(),
            data,
            "{path}"
        );
    }
    app.stop().await;
}

#[tokio::test]
async fn a_wrong_change_is_refused() {
    use reqwest::Method as M;
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    let refused = [
        (M::PUT, "/api/ratings/track/1", json!({ "rating": 6 }), 422),
        (M::PUT, "/api/ratings/track/1", json!({ "rating": 0 }), 422),
        (
            M::PUT,
            "/api/ratings/playlist/1",
            json!({ "rating": 3 }),
            400,
        ),
        (M::PUT, "/api/ratings/track/4", json!({ "rating": 3 }), 404),
        (M::PUT, "/api/ratings/album/3", json!({ "rating": 3 }), 404),
        (
            M::PUT,
            "/api/ratings/artist/99",
            json!({ "rating": 3 }),
            404,
        ),
        (M::PUT, "/api/favorites/track/99", Value::Null, 404),
        (M::PUT, "/api/disabled-tracks/4", Value::Null, 404),
    ];
    for (method, path, body, status) in refused {
        let body = (!body.is_null()).then_some(body);
        assert_eq!(
            send(&app, &anna, method, path, body).await.0,
            status,
            "{path}"
        );
    }
    app.stop().await;
}

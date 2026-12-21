//! What a user may do with the playlists of another user: every route of a playlist in
//! `routes::table`, sent by another user and by an admin, on a private playlist and on a shared
//! one. A new route of a playlist joins the matrix as soon as it is in the table. The sessions,
//! the keys of the apps and the personal stations of others are in `devices.rs`, `app_keys.rs`
//! and `radio_custom.rs`; the playlists of others through the apps in `subsonic_playlists.rs`.

mod common;

use std::io::Cursor;

use common::TestApp;
use common::library::load;
use melodico_server::routes::{self, Route};
use reqwest::{Client, Method};
use serde_json::{Value, json};

/// A PNG of 600 × 600.
fn png() -> Vec<u8> {
    let image = image::RgbImage::from_pixel(600, 600, image::Rgb([200, 40, 40]));
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// Sends `method` `path` with `body` as a page of the app: the status and the JSON body.
async fn send(
    app: &TestApp,
    client: &Client,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let mut request = client
        .request(method, app.url(path))
        .header("sec-fetch-site", "same-origin");
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

/// `route` on the playlist `id`, with a body that reaches its handler: the status and the error
/// code.
async fn call(app: &TestApp, client: &Client, route: &Route, id: i64) -> (u16, String) {
    let image: i64 = sqlx::query_scalar("SELECT cover_id FROM playlists WHERE id=?")
        .bind(id)
        .fetch_one(app.db.read())
        .await
        .unwrap();
    let path = format!("/api{}", route.path)
        .replace("{image}", &image.to_string())
        .replace("{id}", &id.to_string())
        .replace("{position}", "0");
    // An image is asked at one of its sizes.
    let path = if route.path.starts_with("/images/") {
        format!("{path}?size=256")
    } else {
        path
    };
    let mut request = client
        .request(route.method.clone(), app.url(&path))
        .header("sec-fetch-site", "same-origin");
    let json = match (route.method.as_str(), route.path) {
        ("PATCH", "/playlists/{id}") => Some(json!({ "name": "Presa" })),
        (_, "/playlists/{id}/tracks") => Some(json!({ "tracks": [3] })),
        (_, "/playlists/{id}/move") => Some(json!({ "from": 0, "to": 1 })),
        ("PUT", "/playlists/{id}/cover") => Some(json!({"mode":"image","image_id":image})),
        (_, "/playlists/{id}/covers/generate") => Some(json!({ "description": "Un gatto" })),
        _ => None,
    };
    if let Some(json) = json {
        request = request.json(&json);
    } else if route.path.ends_with("/covers/upload") {
        request = request.header("content-type", "image/png").body(png());
    }
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    (
        status,
        body["error"]["code"].as_str().unwrap_or("").to_owned(),
    )
}

/// A playlist of `client` named `name` with the tracks 1 and 2 and an uploaded cover, shared or
/// not: its id.
async fn playlist(app: &TestApp, client: &Client, name: &str, shared: bool) -> i64 {
    let made = send(
        app,
        client,
        Method::POST,
        "/api/playlists",
        Some(json!({ "name": name })),
    )
    .await;
    assert_eq!(made.0, 201, "{}", made.1);
    let id = made.1["id"].as_i64().unwrap();
    let path = format!("/api/playlists/{id}");
    let tracks = Some(json!({ "tracks": [1, 2] }));
    assert_eq!(
        send(app, client, Method::POST, &format!("{path}/tracks"), tracks)
            .await
            .0,
        204
    );
    let shared = Some(json!({ "shared": shared }));
    assert_eq!(send(app, client, Method::PATCH, &path, shared).await.0, 204);
    let cover = client
        .post(app.url(&format!("{path}/covers/upload")))
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "image/png")
        .body(png())
        .send()
        .await
        .unwrap();
    assert_eq!(cover.status(), 201);
    let image: Value = cover.json().await.unwrap();
    let choice = Some(json!({"mode":"image","image_id":image["id"]}));
    assert_eq!(
        send(app, client, Method::PUT, &format!("{path}/cover"), choice)
            .await
            .0,
        204
    );
    id
}

/// The name, the sharing, the tracks and the cover of the playlist `id`, as its owner sees it.
async fn state(app: &TestApp, owner: &Client, id: i64) -> Value {
    let (status, page) = send(
        app,
        owner,
        Method::GET,
        &format!("/api/playlists/{id}"),
        None,
    )
    .await;
    assert_eq!(status, 200, "the playlist {id} is still there");
    let tracks: Vec<&Value> = page["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["track_id"])
        .collect();
    json!([
        page["name"],
        page["shared"],
        tracks,
        page["cover_kind"],
        page["cover_hash"]
    ])
}

#[tokio::test]
async fn only_shared_playlists_are_visible_and_admins_can_manage_their_covers() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    let private = playlist(&app, &anna, "Privata", false).await;
    let shared = playlist(&app, &anna, "Condivisa", true).await;
    let before = (
        state(&app, &anna, private).await,
        state(&app, &anna, shared).await,
    );
    let routes: Vec<Route> = routes::table()
        .into_iter()
        .filter(|r| {
            r.path.starts_with("/playlists/{id}") || r.path.starts_with("/images/playlist/{id}")
        })
        .collect();
    assert!(
        routes.len() >= 16,
        "the routes of a playlist: {}",
        routes.len()
    );
    let mut failures = Vec::new();
    for role in ["user", "admin"] {
        let (_, other) = app.user(&format!("altro-{role}"), role).await;
        for route in &routes {
            let name = format!("{} {} as {role}", route.method, route.path);
            let found = call(&app, &other, route, private).await;
            if found != (404, "not_found".to_owned()) {
                failures.push(format!("{name}, private: {found:?}"));
            }
            let found = call(&app, &other, route, shared).await;
            let expected = match (route.method.as_str(), route.path) {
                ("GET", "/playlists/{id}" | "/images/playlist/{id}") => found.0 == 200,
                ("POST", "/playlists/{id}/copy") => found.0 == 201,
                ("POST", "/playlists/{id}/played") => found.0 == 204,
                ("GET", "/playlists/{id}/covers" | "/images/playlist/{id}/covers/{image}")
                    if role == "admin" =>
                {
                    found.0 == 200
                }
                ("PUT", "/playlists/{id}/cover") if role == "admin" => found.0 == 204,
                ("POST", "/playlists/{id}/covers/upload") if role == "admin" => found.0 == 201,
                ("POST", "/playlists/{id}/cover/prompt") if role == "admin" => found.0 == 200,
                ("POST", "/playlists/{id}/covers/generate") if role == "admin" => {
                    found == (409, "ai_unavailable".into())
                }
                ("DELETE", "/playlists/{id}/covers/{image}") if role == "admin" => {
                    found == (409, "in_use".into())
                }
                _ => found == (403, "not_owner".to_owned()),
            };
            if !expected {
                failures.push(format!("{name}, shared: {found:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let after = (
        state(&app, &anna, private).await,
        state(&app, &anna, shared).await,
    );
    assert_eq!(after, before, "the playlists of anna did not change");
    app.stop().await;
}

#[tokio::test]
async fn an_app_sees_another_user_only_for_an_admin() {
    let app = TestApp::start().await;
    let (_, user) = common::subsonic::app_of(&app, "bruno", "user").await;
    let (_, admin) = common::subsonic::app_of(&app, "capo", "admin").await;
    app.user("anna", "user").await;
    let code = |answer: Value| answer["error"]["code"].as_i64();
    let answer = common::subsonic::call(&app, "getUser", &format!("username=anna&{user}")).await;
    assert_eq!(code(answer), Some(50));
    let answer = common::subsonic::call(&app, "getUser", &format!("username=anna&{admin}")).await;
    assert_eq!(
        (code(answer.clone()), &answer["user"]["username"]),
        (None, &json!("anna"))
    );
    app.stop().await;
}

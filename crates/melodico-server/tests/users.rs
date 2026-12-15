//! `/api/admin/users`: the list of the Users page, the rights, disabling, enabling and
//! deleting, the email; only admins, never on their own account, and never the last admin.

mod common;

use std::time::Instant;

use common::TestApp;
use common::library::load;
use melodico_core::now_playing::{Entry, State};
use reqwest::Method;
use serde_json::{Value, json};

/// `method path` from a page of the app with the cookies of `client`, and `body` as JSON.
async fn send(
    app: &TestApp,
    client: &reqwest::Client,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> reqwest::Response {
    let request = client
        .request(method, app.url(path))
        .header("sec-fetch-site", "same-origin");
    let request = match body {
        Some(body) => request.json(&body),
        None => request,
    };
    request.send().await.unwrap()
}

/// The status and the error code of a request.
async fn outcome(response: reqwest::Response) -> (u16, Option<String>) {
    let status = response.status().as_u16();
    let body: Option<Value> = response.json().await.ok();
    let code = body.and_then(|b| b["error"]["code"].as_str().map(str::to_owned));
    (status, code)
}

async fn users(app: &TestApp, admin: &reqwest::Client) -> Value {
    let response = send(app, admin, Method::GET, "/api/admin/users", None).await;
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

fn find<'a>(list: &'a Value, username: &str) -> &'a Value {
    list["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == username)
        .unwrap()
}

async fn me(app: &TestApp, client: &reqwest::Client) -> u16 {
    send(app, client, Method::GET, "/api/auth/me", None)
        .await
        .status()
        .as_u16()
}

#[tokio::test]
async fn only_an_admin_manages_the_users() {
    let app = TestApp::start().await;
    let (marco, user) = app.user("marco", "user").await;
    let (_, listener) = app.user("ospite", "listener").await;
    let routes = [
        (Method::GET, "/api/admin/users".to_owned(), None),
        (
            Method::PATCH,
            format!("/api/admin/users/{marco}"),
            Some(json!({ "role": "admin" })),
        ),
        (
            Method::POST,
            format!("/api/admin/users/{marco}/disable"),
            None,
        ),
        (
            Method::POST,
            format!("/api/admin/users/{marco}/enable"),
            None,
        ),
        (Method::DELETE, format!("/api/admin/users/{marco}"), None),
        (
            Method::PUT,
            format!("/api/admin/users/{marco}/email"),
            Some(json!({ "email": "x@example.org" })),
        ),
    ];
    for (method, path, body) in routes {
        let anonymous = send(&app, &app.client, method.clone(), &path, body.clone()).await;
        assert_eq!(outcome(anonymous).await.0, 401, "{method} {path}");
        for client in [&user, &listener] {
            let refused = send(&app, client, method.clone(), &path, body.clone()).await;
            let expected = (403, Some("forbidden".to_owned()));
            assert_eq!(outcome(refused).await, expected, "{method} {path}");
        }
    }
    assert_eq!(me(&app, &user).await, 200, "nothing changed");
    app.stop().await;
}

#[tokio::test]
async fn the_list_shows_rights_activity_plays_and_what_plays_now() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (giulia, admin) = app.user("giulia", "admin").await;
    let (marco, _marco) = app.user("marco", "user").await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "UPDATE users SET email = 'marco@casa.lan', last_seen_at = 1000 WHERE id = {marco};
         INSERT INTO plays (user_id, track_id, played_at, source) VALUES ({marco}, 1, 10, 'web');
         INSERT INTO playlists (owner_id, name, shared) VALUES ({marco}, 'Ours', 1);"
    )))
    .execute(app.db.write())
    .await
    .unwrap();
    let entry = Entry {
        user_id: giulia,
        track_id: 1,
        state: State::Playing,
        position_ms: 0,
        client: "melodico web".to_owned(),
        updated_at: 0,
    };
    app.state.now_playing.set("s", Some(entry), Instant::now());

    let list = users(&app, &admin).await;
    assert_eq!(
        list["libraries"],
        json!({ "tracks": 3, "audiobooks": 0, "stations": 0 })
    );
    let (giulia, marco) = (find(&list, "giulia"), find(&list, "marco"));
    assert_eq!(giulia["role"], "admin");
    assert_eq!(giulia["online"], true);
    assert_eq!(giulia["now_playing"][0]["track_id"], 1);
    assert_eq!(
        list["playing"].as_array().unwrap().len(),
        1,
        "the track that plays"
    );
    assert_eq!(list["playing"][0]["id"], 1);
    assert!(list["playing"][0]["title"].is_string());
    assert_eq!(giulia["email"], Value::Null);
    assert_eq!(marco["email"], "marco@casa.lan");
    assert_eq!(marco["online"], false, "seen long ago");
    assert_eq!(marco["last_seen_at"], 1000);
    assert_eq!(
        (marco["plays"].clone(), marco["shared_playlists"].clone()),
        (json!(1), json!(1))
    );
    assert_eq!(
        marco["permissions"],
        json!(["download_originals", "share_playlists", "app_access"])
    );
    assert_eq!(marco["overrides"], json!({}));
    assert_eq!(
        marco["libraries"],
        json!({ "music": true, "audiobooks": true, "radio": true })
    );
    assert_eq!(marco["max_quality"], "original");
    assert_eq!(marco["disabled"], false);
    assert!(marco["created_at"].as_i64().unwrap() > 0);
    app.stop().await;
}

#[tokio::test]
async fn an_admin_changes_the_rights_and_they_apply_at_once() {
    let app = TestApp::start().await;
    let (giulia, admin) = app.user("giulia", "admin").await;
    let (marco, client) = app.user("marco", "user").await;
    let path = format!("/api/admin/users/{marco}");
    let change = json!({ "role": "listener", "overrides": { "use_ai": true } });
    let response = send(&app, &admin, Method::PATCH, &path, Some(change)).await;
    assert_eq!(response.status(), 204);
    let change = json!({ "libraries": { "music": true, "audiobooks": false, "radio": false },
                        "max_quality": "128" });
    let response = send(&app, &admin, Method::PATCH, &path, Some(change)).await;
    assert_eq!(response.status(), 204);
    let seen: Value = send(&app, &client, Method::GET, "/api/auth/me", None)
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(seen["role"], "listener", "the first change stays");
    assert_eq!(seen["permissions"], json!(["app_access", "use_ai"]));
    assert_eq!(seen["libraries"], json!(["music"]));
    assert_eq!(seen["max_quality"], "128");

    // The number 320 is a wrong value too, not broken JSON.
    for body in [
        json!({ "role": "owner" }),
        json!({ "color": "red" }),
        json!({ "max_quality": 320 }),
    ] {
        let refused = send(&app, &admin, Method::PATCH, &path, Some(body)).await;
        assert_eq!(
            outcome(refused).await,
            (422, Some("invalid_request".to_owned()))
        );
    }
    let missing = send(
        &app,
        &admin,
        Method::PATCH,
        "/api/admin/users/999",
        Some(json!({})),
    )
    .await;
    assert_eq!(outcome(missing).await, (404, Some("not_found".to_owned())));

    // "Sei tu: non puoi cambiare il tuo ruolo", even with another admin.
    app.user("sara", "admin").await;
    let mine = format!("/api/admin/users/{giulia}");
    let own = send(
        &app,
        &admin,
        Method::PATCH,
        &mine,
        Some(json!({ "role": "user" })),
    )
    .await;
    assert_eq!(outcome(own).await, (409, Some("own_account".to_owned())));
    let own = json!({ "role": "admin", "max_quality": "320" });
    let response = send(&app, &admin, Method::PATCH, &mine, Some(own)).await;
    assert_eq!(response.status(), 204, "the same role and another quality");
    app.stop().await;
}

#[tokio::test]
async fn a_disabled_user_is_signed_out_until_enabled_again() {
    let app = TestApp::start().await;
    let (giulia, admin) = app.user("giulia", "admin").await;
    let (marco, client) = app.user("marco", "user").await;
    let disable = format!("/api/admin/users/{marco}/disable");
    let response = send(&app, &admin, Method::POST, &disable, None).await;
    assert_eq!(response.status(), 204);
    assert_eq!(me(&app, &client).await, 401);
    assert_eq!(find(&users(&app, &admin).await, "marco")["disabled"], true);
    let enable = format!("/api/admin/users/{marco}/enable");
    let response = send(&app, &admin, Method::POST, &enable, None).await;
    assert_eq!(response.status(), 204);
    assert_eq!(find(&users(&app, &admin).await, "marco")["disabled"], false);
    assert_eq!(me(&app, &client).await, 401, "its sessions ended");

    let own = format!("/api/admin/users/{giulia}/disable");
    let own = send(&app, &admin, Method::POST, &own, None).await;
    assert_eq!(outcome(own).await, (409, Some("own_account".to_owned())));
    let missing = send(
        &app,
        &admin,
        Method::POST,
        "/api/admin/users/999/disable",
        None,
    )
    .await;
    assert_eq!(outcome(missing).await.0, 404);
    assert_eq!(me(&app, &admin).await, 200);
    app.stop().await;
}

#[tokio::test]
async fn a_deleted_user_takes_its_shared_playlists_away_from_everyone() {
    let app = TestApp::start().await;
    let (giulia, admin) = app.user("giulia", "admin").await;
    let (marco, client) = app.user("marco", "user").await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO playlists (owner_id, name, shared) VALUES ({marco}, 'Ours', 1);"
    )))
    .execute(app.db.write())
    .await
    .unwrap();
    let shared = |list: Value| list.as_array().unwrap().len();
    let playlists = || async {
        let response = send(&app, &admin, Method::GET, "/api/playlists", None).await;
        shared(response.json().await.unwrap())
    };
    assert_eq!(playlists().await, 1);
    let entry = Entry {
        user_id: marco,
        track_id: 1,
        state: State::Playing,
        position_ms: 0,
        client: "melodico web".to_owned(),
        updated_at: 0,
    };
    app.state.now_playing.set("s", Some(entry), Instant::now());

    let path = format!("/api/admin/users/{marco}");
    let response = send(&app, &admin, Method::DELETE, &path, None).await;
    assert_eq!(response.status(), 204);
    assert_eq!(me(&app, &client).await, 401);
    // What it played goes too: the next user created may get its id.
    assert_eq!(
        app.state.now_playing.list(Instant::now()),
        Vec::<Entry>::new()
    );
    assert_eq!(playlists().await, 0);
    let list = users(&app, &admin).await;
    assert_eq!(list["users"].as_array().unwrap().len(), 1);
    let again = send(&app, &admin, Method::DELETE, &path, None).await;
    assert_eq!(outcome(again).await, (404, Some("not_found".to_owned())));

    // An admin does not delete their own account, even the last one.
    let own = format!("/api/admin/users/{giulia}");
    let own = send(&app, &admin, Method::DELETE, &own, None).await;
    assert_eq!(outcome(own).await, (409, Some("own_account".to_owned())));
    app.stop().await;
}

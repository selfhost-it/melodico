//! `POST /api/admin/users`: an admin creates a user with a username, a password, an
//! optional email and its rights; the user then signs in with that password.

mod common;

use common::TestApp;
use reqwest::Method;
use serde_json::{Value, json};

const PASSWORD: &str = "correct horse battery";

/// `method path` from a page of the app with the cookies of `client`, and `body` as JSON.
async fn send(
    app: &TestApp,
    client: &reqwest::Client,
    method: Method,
    path: &str,
    body: Value,
) -> reqwest::Response {
    client
        .request(method, app.url(path))
        .header("sec-fetch-site", "same-origin")
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn create(app: &TestApp, admin: &reqwest::Client, body: Value) -> reqwest::Response {
    send(app, admin, Method::POST, "/api/admin/users", body).await
}

/// The status and the error code of a request.
async fn outcome(response: reqwest::Response) -> (u16, String) {
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap_or_default();
    let code = body["error"]["code"].as_str().unwrap_or_default();
    (status, code.to_owned())
}

fn find<'a>(list: &'a Value, username: &str) -> Option<&'a Value> {
    list["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == username)
}

async fn list(app: &TestApp, admin: &reqwest::Client) -> Value {
    let response = admin
        .get(app.url("/api/admin/users"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

#[tokio::test]
async fn only_an_admin_creates_users() {
    let app = TestApp::start().await;
    let (_, user) = app.user("marco", "user").await;
    let body = json!({ "username": "nuovo", "password": PASSWORD, "role": "user" });
    let anonymous = create(&app, &app.client, body.clone()).await;
    assert_eq!(anonymous.status(), 401);
    let refused = create(&app, &user, body).await;
    assert_eq!(outcome(refused).await, (403, "forbidden".to_owned()));
    app.stop().await;
}

#[tokio::test]
async fn the_new_user_signs_in_with_the_password_and_has_the_rights() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("giulia", "admin").await;
    let body = json!({
        "username": "  marta  ",
        "password": PASSWORD,
        "email": " marta@casa.lan ",
        "role": "listener",
        "overrides": { "use_ai": true },
        "libraries": { "music": true, "audiobooks": false, "radio": true },
        "max_quality": "320"
    });
    let created = create(&app, &admin, body).await;
    assert_eq!(created.status(), 201);
    assert!(created.headers().get("set-cookie").is_none(), "no session");
    let id = created.json::<Value>().await.unwrap()["id"]
        .as_i64()
        .unwrap();

    let users = list(&app, &admin).await;
    let marta = find(&users, "marta").expect("the username, trimmed");
    assert_eq!(marta["id"], id);
    assert_eq!(marta["display_name"], "marta");
    assert_eq!(marta["email"], "marta@casa.lan");
    assert_eq!(marta["role"], "listener");
    assert_eq!(marta["overrides"], json!({ "use_ai": true }));
    assert_eq!(marta["libraries"]["audiobooks"], false);
    assert_eq!(marta["max_quality"], "320");
    assert_eq!(marta["oidc"], false);
    assert_eq!(marta["local_password"], true);

    let login = json!({ "username": "marta", "password": PASSWORD });
    let signed_in = send(&app, &app.client, Method::POST, "/api/auth/login", login).await;
    assert_eq!(signed_in.status(), 200);
    app.stop().await;
}

#[tokio::test]
async fn the_rights_default_to_every_library_in_the_original_quality() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("giulia", "admin").await;
    let body = json!({ "username": "luca", "password": PASSWORD, "role": "user", "email": "" });
    assert_eq!(create(&app, &admin, body).await.status(), 201);
    let users = list(&app, &admin).await;
    let luca = find(&users, "luca").unwrap();
    assert_eq!(luca["email"], Value::Null, "an empty email is none");
    assert_eq!(luca["overrides"], json!({}));
    assert_eq!(
        luca["libraries"],
        json!({ "music": true, "audiobooks": true, "radio": true })
    );
    assert_eq!(luca["max_quality"], "original");
    app.stop().await;
}

#[tokio::test]
async fn a_body_not_valid_is_refused() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("giulia", "admin").await;
    let cases = [
        (
            json!({ "username": "  ", "password": PASSWORD, "role": "user" }),
            422,
            "invalid_username",
        ),
        (
            json!({ "username": "anna", "password": "corta", "role": "user" }),
            422,
            "weak_password",
        ),
        (
            json!({ "username": "anna", "password": PASSWORD, "role": "user", "email": "anna" }),
            422,
            "invalid_request",
        ),
        (
            json!({ "username": "giulia", "password": PASSWORD, "role": "user" }),
            409,
            "username_taken",
        ),
        (
            json!({ "username": "GIULIA", "password": PASSWORD, "role": "user" }),
            409,
            "username_taken",
        ),
    ];
    for (body, status, code) in cases {
        let answer = outcome(create(&app, &admin, body.clone()).await).await;
        assert_eq!(answer, (status, code.to_owned()), "{body}");
    }
    let unknown = json!({ "username": "anna", "password": PASSWORD, "role": "user", "oidc": true });
    assert_eq!(create(&app, &admin, unknown).await.status(), 422);
    assert!(find(&list(&app, &admin).await, "anna").is_none());
    app.stop().await;
}

#[tokio::test]
async fn of_two_requests_at_once_for_a_name_one_creates_the_user() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("giulia", "admin").await;
    let body = json!({ "username": "doppio", "password": PASSWORD, "role": "user" });
    let (first, second) = tokio::join!(
        create(&app, &admin, body.clone()),
        create(&app, &admin, body.clone())
    );
    let mut statuses = [first.status().as_u16(), second.status().as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    let loser = if first.status() == 409 { first } else { second };
    assert_eq!(outcome(loser).await.1, "username_taken");
    app.stop().await;
}

//! The keys of the Subsonic apps: a user creates, lists and revokes them; they join the devices.

mod common;

use common::TestApp;
use reqwest::Method;
use serde_json::{Value, json};

async fn send(
    app: &TestApp,
    client: &reqwest::Client,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> reqwest::Response {
    let mut request = client
        .request(method, app.url(path))
        .header("sec-fetch-site", "same-origin");
    if let Some(body) = body {
        request = request.json(&body);
    }
    request.send().await.unwrap()
}

/// A new key named `name`: the answer of the API.
async fn create(app: &TestApp, client: &reqwest::Client, name: &str) -> Value {
    let body = json!({ "name": name });
    let response = send(app, client, Method::POST, "/api/me/app-keys", Some(body)).await;
    assert_eq!(response.status(), 201);
    response.json().await.unwrap()
}

async fn get(app: &TestApp, client: &reqwest::Client, path: &str) -> Vec<Value> {
    let response = send(app, client, Method::GET, path, None).await;
    assert_eq!(response.status(), 200, "{path}");
    response.json().await.unwrap()
}

#[tokio::test]
async fn a_key_is_shown_once_and_then_only_its_end() {
    let app = TestApp::start().await;
    let (_, client) = app.user("giulia", "listener").await;
    let created = create(&app, &client, "  Symfonium · telefono ").await;
    let key = created["key"].as_str().unwrap();
    assert_eq!(key.len(), 24, "{key}");
    assert!(key.bytes().all(|b| b.is_ascii_alphanumeric()), "{key}");
    assert_eq!(created["name"], "Symfonium · telefono");

    let list = send(&app, &client, Method::GET, "/api/me/app-keys", None).await;
    let text = list.text().await.unwrap();
    assert!(!text.contains(key), "the list never shows the key: {text}");
    let list: Vec<Value> = serde_json::from_str(&text).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["id"], created["id"]);
    assert_eq!(list[0]["name"], "Symfonium · telefono");
    assert_eq!(list[0]["hint"], key[20..]);
    assert_eq!(list[0]["reenter"], false);
    assert_eq!(list[0]["last_used_at"], Value::Null);

    let other = create(&app, &client, "Symfonium · telefono").await;
    assert_ne!(other["key"], created["key"], "every key is new");
    app.stop().await;
}

#[tokio::test]
async fn a_revoked_key_leaves_the_list_and_others_cannot_revoke_it() {
    let app = TestApp::start().await;
    let (_, giulia) = app.user("giulia", "user").await;
    let (_, marco) = app.user("marco", "user").await;
    let created = create(&app, &giulia, "Feishin").await;
    let path = format!("/api/me/app-keys/{}", created["id"]);
    let status = |response: reqwest::Response| response.status().as_u16();
    assert_eq!(
        status(send(&app, &marco, Method::DELETE, &path, None).await),
        404
    );
    assert_eq!(get(&app, &giulia, "/api/me/app-keys").await.len(), 1);
    assert_eq!(
        status(send(&app, &giulia, Method::DELETE, &path, None).await),
        204
    );
    assert_eq!(
        get(&app, &giulia, "/api/me/app-keys").await,
        Vec::<Value>::new()
    );
    assert_eq!(
        status(send(&app, &giulia, Method::DELETE, &path, None).await),
        404
    );
    app.stop().await;
}

#[tokio::test]
async fn without_app_access_the_keys_are_forbidden() {
    let app = TestApp::start().await;
    let (id, client) = app.user("giulia", "user").await;
    sqlx::query("UPDATE users SET perm_overrides = '{\"app_access\": false}' WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let body = json!({ "name": "Telefono" });
    for (method, path, body) in [
        (Method::GET, "/api/me/app-keys", None),
        (Method::POST, "/api/me/app-keys", Some(body)),
        (Method::DELETE, "/api/me/app-keys/1", None),
    ] {
        let response = send(&app, &client, method, path, body).await;
        assert_eq!(response.status(), 403, "{path}");
        let error: Value = response.json().await.unwrap();
        assert_eq!(error["error"]["code"], "forbidden_permission");
    }
    app.stop().await;
}

#[tokio::test]
async fn a_name_must_be_valid() {
    let app = TestApp::start().await;
    let (_, client) = app.user("giulia", "user").await;
    let long = "x".repeat(101);
    for body in [
        json!({ "name": "  " }),
        json!({ "name": long }),
        json!({ "name": "a\nb" }),
        json!({ "name": "Telefono", "key": "mine" }),
        json!({}),
    ] {
        let response = send(
            &app,
            &client,
            Method::POST,
            "/api/me/app-keys",
            Some(body.clone()),
        )
        .await;
        assert_eq!(response.status(), 422, "{body}");
    }
    assert_eq!(
        get(&app, &client, "/api/me/app-keys").await,
        Vec::<Value>::new()
    );
    app.stop().await;
}

#[tokio::test]
async fn keys_join_the_devices_but_the_sessions_api_cannot_end_them() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    let (id, client) = app.user("giulia", "user").await;
    let created = create(&app, &client, "Substreamer · telefono").await;
    sqlx::query(
        "UPDATE app_keys SET last_used_at = 4102444800, last_ip = '203.0.113.9',
                             last_client = 'Substreamer' WHERE id = ?",
    )
    .bind(created["id"].as_i64().unwrap())
    .execute(app.db.write())
    .await
    .unwrap();

    let devices = get(&app, &client, "/api/me/sessions").await;
    assert_eq!(devices.len(), 2);
    let key = &devices[0];
    assert_eq!(key["kind"], "app_key", "the latest used first: {devices:?}");
    assert_eq!(key["id"], created["id"]);
    assert_eq!(key["device"], "Substreamer · telefono");
    assert_eq!(key["client"], "Substreamer");
    assert_eq!(key["ip"], "203.0.113.9");
    assert_eq!(key["place"], "away");
    assert_eq!(key["last_seen_at"], 4_102_444_800_i64);
    assert_eq!(key["current"], false);
    assert_eq!(devices[1]["kind"], "session");
    let of_user = get(&app, &admin, &format!("/api/admin/users/{id}/sessions")).await;
    assert_eq!(of_user.len(), 2);
    assert_eq!(of_user[0], devices[0]);

    let path = format!("/api/me/sessions/{}", created["id"]);
    let ended = send(&app, &client, Method::DELETE, &path, None).await;
    assert_eq!(ended.status(), 404);
    let others = send(
        &app,
        &client,
        Method::POST,
        "/api/me/sessions/revoke-others",
        None,
    )
    .await;
    assert_eq!(others.status(), 200);
    assert_eq!(get(&app, &client, "/api/me/app-keys").await.len(), 1);
    app.stop().await;
}

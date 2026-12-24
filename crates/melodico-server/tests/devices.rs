//! Sessions as devices: a user sees and ends their own, an admin those of anyone.

mod common;

use common::TestApp;
use common::http::send;
use melodico_server::Site;
use reqwest::Method;
use serde_json::{Value, json};

const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";

async fn devices(app: &TestApp, client: &reqwest::Client, path: &str) -> Vec<Value> {
    let response = send(app, client, Method::GET, path, None).await;
    assert_eq!(response.status(), 200, "{path}");
    response.json().await.unwrap()
}

async fn me(app: &TestApp, client: &reqwest::Client) -> u16 {
    send(app, client, Method::GET, "/api/auth/me", None)
        .await
        .status()
        .as_u16()
}

fn home() -> Site {
    Site {
        home_networks: vec!["192.168.1.0/24".parse().unwrap()],
        ..Site::default()
    }
}

#[tokio::test]
async fn a_user_sees_and_ends_their_sessions() {
    let app = TestApp::start_with(home()).await;
    let (id, laptop) = app.user("giulia", "user").await;
    let phone = app.session(id, Some(FIREFOX), Some("192.168.1.20")).await;
    let away = app.session(id, None, Some("203.0.113.9")).await;

    let list = devices(&app, &laptop, "/api/me/sessions").await;
    assert_eq!(list.len(), 3);
    let current: Vec<_> = list.iter().filter(|d| d["current"] == true).collect();
    assert_eq!(current.len(), 1);
    let firefox = list
        .iter()
        .find(|d| d["device"] == "Firefox · Linux")
        .unwrap();
    assert_eq!(firefox["place"], "home");
    assert_eq!(firefox["ip"], "192.168.1.20");
    assert_eq!(firefox["mobile"], false);
    assert!(firefox["last_seen_at"].as_i64().unwrap() > 0);
    let other = list.iter().find(|d| d["ip"] == "203.0.113.9").unwrap();
    assert_eq!(other["place"], "away");
    assert_eq!(other["device"], Value::Null);

    let path = format!("/api/me/sessions/{}", firefox["id"].as_str().unwrap());
    assert_eq!(
        send(&app, &laptop, Method::DELETE, &path, None)
            .await
            .status(),
        204
    );
    assert_eq!(me(&app, &phone).await, 401);
    assert_eq!(
        send(&app, &laptop, Method::DELETE, &path, None)
            .await
            .status(),
        404
    );

    let ended = send(
        &app,
        &laptop,
        Method::POST,
        "/api/me/sessions/revoke-others",
        None,
    )
    .await;
    let ended: Value = ended.json().await.unwrap();
    assert_eq!(ended["revoked"], 1);
    assert_eq!(me(&app, &away).await, 401);
    assert_eq!(me(&app, &laptop).await, 200, "this device stays");
    assert_eq!(devices(&app, &laptop, "/api/me/sessions").await.len(), 1);
    app.stop().await;
}

#[tokio::test]
async fn a_user_neither_sees_nor_ends_the_sessions_of_others() {
    let app = TestApp::start().await;
    let (_, giulia) = app.user("giulia", "user").await;
    let (marco_id, marco) = app.user("marco", "user").await;
    let theirs = devices(&app, &marco, "/api/me/sessions").await;
    let path = format!("/api/me/sessions/{}", theirs[0]["id"].as_str().unwrap());
    assert_eq!(
        send(&app, &giulia, Method::DELETE, &path, None)
            .await
            .status(),
        404
    );
    assert_eq!(me(&app, &marco).await, 200);
    let mine = devices(&app, &giulia, "/api/me/sessions").await;
    assert_eq!(mine.len(), 1);
    assert_ne!(mine[0]["id"], theirs[0]["id"]);

    for (method, path) in [
        (Method::GET, format!("/api/admin/users/{marco_id}/sessions")),
        (
            Method::POST,
            format!("/api/admin/users/{marco_id}/logout-all"),
        ),
    ] {
        assert_eq!(
            send(&app, &giulia, method.clone(), &path, None)
                .await
                .status(),
            403
        );
        assert_eq!(
            send(&app, &app.client, method, &path, None).await.status(),
            401
        );
    }
    for path in ["/api/me/sessions", "/api/me/sessions/revoke-others"] {
        let method = if path.ends_with("others") {
            Method::POST
        } else {
            Method::GET
        };
        assert_eq!(
            send(&app, &app.client, method, path, None).await.status(),
            401
        );
    }
    app.stop().await;
}

#[tokio::test]
async fn an_admin_signs_a_user_out_of_every_device_at_once() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("admin", "admin").await;
    let (marco_id, laptop) = app.user("marco", "user").await;
    let phone = app.session(marco_id, Some(FIREFOX), None).await;
    let path = format!("/api/admin/users/{marco_id}/sessions");
    let list = devices(&app, &admin, &path).await;
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|d| d["current"] == false));

    let response = send(
        &app,
        &admin,
        Method::POST,
        &format!("/api/admin/users/{marco_id}/logout-all"),
        None,
    )
    .await;
    assert_eq!(response.status(), 200);
    let ended: Value = response.json().await.unwrap();
    assert_eq!(ended["revoked"], 2);
    assert_eq!(me(&app, &laptop).await, 401);
    assert_eq!(me(&app, &phone).await, 401);
    assert_eq!(devices(&app, &admin, &path).await, Vec::<Value>::new());
    assert_eq!(me(&app, &admin).await, 200);

    let missing = send(
        &app,
        &admin,
        Method::POST,
        "/api/admin/users/999/logout-all",
        None,
    )
    .await;
    assert_eq!(missing.status(), 404);
    let missing = send(
        &app,
        &admin,
        Method::GET,
        "/api/admin/users/999/sessions",
        None,
    )
    .await;
    assert_eq!(missing.status(), 404);
    app.stop().await;
}

#[tokio::test]
async fn an_admin_ends_one_device_of_a_user() {
    let app = TestApp::start().await;
    let (admin_id, admin) = app.user("admin", "admin").await;
    let (_, giulia) = app.user("giulia", "user").await;
    let (marco_id, laptop) = app.user("marco", "user").await;
    let phone = app.session(marco_id, Some(FIREFOX), None).await;
    let body = json!({ "name": "Symfonium" });
    let (status, key) =
        common::http::send_json(&app, &laptop, Method::POST, "/api/me/app-keys", Some(body)).await;
    assert_eq!(status, 201);
    let list = devices(
        &app,
        &admin,
        &format!("/api/admin/users/{marco_id}/sessions"),
    )
    .await;
    let firefox = list
        .iter()
        .find(|d| d["device"] == "Firefox · Linux")
        .unwrap();
    let session = firefox["id"].as_str().unwrap();
    let end = format!("/api/admin/users/{marco_id}/sessions/{session}");
    let revoke = format!("/api/admin/users/{marco_id}/app-keys/{}", key["id"]);

    for path in [&end, &revoke] {
        let response = send(&app, &giulia, Method::DELETE, path, None).await;
        assert_eq!(response.status(), 403, "{path}");
    }
    let elsewhere = format!("/api/admin/users/{admin_id}/sessions/{session}");
    let response = send(&app, &admin, Method::DELETE, &elsewhere, None).await;
    assert_eq!(response.status(), 404, "a session of another user");
    assert_eq!(me(&app, &phone).await, 200);

    assert_eq!(
        send(&app, &admin, Method::DELETE, &end, None)
            .await
            .status(),
        204
    );
    assert_eq!(me(&app, &phone).await, 401);
    assert_eq!(me(&app, &laptop).await, 200, "the other device stays");
    assert_eq!(
        send(&app, &admin, Method::DELETE, &end, None)
            .await
            .status(),
        404
    );

    assert_eq!(
        send(&app, &admin, Method::DELETE, &revoke, None)
            .await
            .status(),
        204
    );
    assert_eq!(
        send(&app, &admin, Method::DELETE, &revoke, None)
            .await
            .status(),
        404
    );
    let list = devices(
        &app,
        &admin,
        &format!("/api/admin/users/{marco_id}/sessions"),
    )
    .await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["kind"], "session");
    app.stop().await;
}

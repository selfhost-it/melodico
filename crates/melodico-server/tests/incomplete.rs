//! An acknowledgement belongs to one exact diagnosis and only to music administrators.
mod common;

use common::{TestApp, http::send, library};
use reqwest::{Client, Method};
use serde_json::{Value, json};

const PATH: &str = "/api/admin/library/health/incomplete";

async fn get(app: &TestApp, admin: &Client, path: &str) -> Value {
    let response = send(app, admin, Method::GET, path, None).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["cache-control"], "no-store");
    response.json().await.unwrap()
}

#[tokio::test]
async fn stale_acknowledgements_and_access_checks() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (uid, admin) = app.user("ada", "admin").await;
    let (_, user) = app.user("lea", "user").await;
    sqlx::query("UPDATE tracks SET file_tags=json_object('album','Set','track', CASE WHEN id=2 THEN 3 ELSE 1 END,'track_total', CASE WHEN id=3 THEN 2 ELSE 3 END)")
        .execute(app.db.write()).await.unwrap();
    let a = get(&app, &admin, &format!("{PATH}?limit=1")).await;
    assert_eq!(a["total"], 2);
    let first = &a["items"][0];
    assert_eq!(first["id"], 1);
    assert_eq!(first["gaps"], json!([{"disc":1,"first":2,"last":2}]));
    let b = get(
        &app,
        &admin,
        &format!("{PATH}?cursor={}", a["next"].as_str().unwrap()),
    )
    .await;
    assert_eq!(b["items"][0]["id"], 2);
    assert!(b["next"].is_null());
    let endpoint = format!("{PATH}/1/accept");
    let accept = |client| {
        send(
            &app,
            client,
            Method::POST,
            &endpoint,
            Some(json!({"signature": first["signature"]})),
        )
    };
    assert_eq!(accept(&user).await.status(), 403);
    assert_eq!(accept(&admin).await.status(), 204);
    assert_eq!(get(&app, &admin, PATH).await["total"], 1);
    sqlx::query("UPDATE tracks SET file_tags=json_set(file_tags,'$.track',2) WHERE id=2")
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(accept(&admin).await.status(), 409);
    assert_eq!(get(&app, &admin, PATH).await["total"], 2);
    sqlx::query("UPDATE tracks SET file_tags=json_set(file_tags,'$.album','Other') WHERE id=2")
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(get(&app, &admin, PATH).await["total"], 1);
    sqlx::query("UPDATE users SET lib_music=0 WHERE id=?")
        .bind(uid)
        .execute(app.db.write())
        .await
        .unwrap();
    for client in [&user, &admin] {
        assert_eq!(
            send(&app, client, Method::GET, PATH, None).await.status(),
            403
        );
        assert_eq!(accept(client).await.status(), 403);
    }
    app.stop().await;
}

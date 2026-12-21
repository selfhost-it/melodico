#[path = "audiobooks/author_fixture.rs"]
mod author_fixture;
mod common;
#[allow(dead_code)]
#[path = "audiobooks/fixture.rs"]
mod fixture;

use fixture::{api, get, start};
use serde_json::{Value, json};

const AUTHORS: &str = "/api/audiobooks/authors";

#[tokio::test]
async fn author_ids_follow_the_credits_on_cards_and_details() {
    let (app, router, cookie) = start().await;
    let authors = get(&router, &cookie, AUTHORS).await;
    let ada = authors["items"][0]["id"].as_i64().unwrap();
    assert_eq!(
        authors,
        json!({"items":[{"id":ada,"name":"Ada North","tag_name":"Ada North",
            "sort_name":null,"image":null}]})
    );
    let books = get(&router, &cookie, "/api/audiobooks").await;
    for book in books["items"].as_array().unwrap() {
        assert_eq!(book["author_ids"], json!([ada]));
    }
    let detail = "/api/audiobooks/1";
    assert_eq!(
        get(&router, &cookie, detail).await["book"]["author_ids"],
        json!([ada])
    );

    sqlx::raw_sql(
        r#"UPDATE audiobook_authors SET image_ref='ada.jpg',image_hash='abc';
           UPDATE audiobooks SET authors='["Mia Vale","ADA NORTH"]' WHERE id=1;"#,
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let updated = get(&router, &cookie, AUTHORS).await;
    assert_eq!(updated["items"][0]["image"], "abc");
    assert_eq!(updated["items"][1]["name"], "Mia Vale");
    let mia = updated["items"][1]["id"].as_i64().unwrap();
    let book = &get(&router, &cookie, detail).await["book"];
    assert_eq!(book["author_ids"], json!([mia, ada]));
    assert_eq!(book["authors"], json!(["Mia Vale", "ADA NORTH"]));
    app.stop().await;
}

#[tokio::test]
async fn authors_require_a_session_and_audiobook_access() {
    let (app, router, cookie) = start().await;
    let denied = api(&router, "", "GET", AUTHORS, Value::Null, 401).await;
    assert_eq!(denied["error"]["code"], "unauthorized");
    sqlx::query("UPDATE users SET lib_music=1,lib_audiobooks=0")
        .execute(app.db.write())
        .await
        .unwrap();
    let denied = api(&router, &cookie, "GET", AUTHORS, Value::Null, 403).await;
    assert_eq!(denied["error"]["code"], "forbidden_library");
    app.stop().await;
}

const ADA: &str = "/api/audiobooks/authors/1";

#[tokio::test]
async fn editing_an_author_notifies_listeners_and_keeps_book_credits() {
    let (app, admin) = author_fixture::authors_app().await;
    let mut stream = common::sse::open(&app, &admin).await;
    let response = admin
        .patch(app.url(ADA))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({"name":"A. North", "sort_name":"North, A."}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let updated = response.json::<Value>().await.unwrap();
    assert_eq!(
        updated,
        json!({"id":1, "name":"A. North", "sort_name":"North, A.",
        "tag_name":"Ada North", "image":null, "bio":null, "linked":false})
    );
    author_fixture::author_event(&mut stream, 1).await;
    drop(stream);
    let get_json = async |path: &str| {
        admin
            .get(app.url(path))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()
    };
    assert_eq!(get_json(ADA).await, updated);
    let list = get_json(AUTHORS).await;
    assert_eq!(list["items"][0]["name"], "A. North");
    assert_eq!(list["items"][0]["tag_name"], "Ada North");
    assert_eq!(list["items"][0]["sort_name"], "North, A.");
    let book = get_json("/api/audiobooks/1").await;
    assert_eq!(book["book"]["authors"], json!(["Ada North", "Mia Vale"]));
    assert_eq!(book["book"]["author_ids"], json!([1, 2]));
    app.stop().await;
}

#[tokio::test]
async fn author_details_validate_access_credits_and_names() {
    let (app, router, cookie) = start().await;
    let (id, _) = app.user("editor", "admin").await;
    let admin = app.cookie(id, None, None).await;
    assert_eq!(get(&router, &cookie, ADA).await["name"], "Ada North");
    for method in ["GET", "PATCH"] {
        api(&router, "", method, ADA, json!({}), 401).await;
        api(
            &router,
            &admin,
            method,
            "/api/audiobooks/authors/99",
            json!({}),
            404,
        )
        .await;
    }
    let denied = api(&router, &cookie, "PATCH", ADA, json!({}), 403).await;
    assert_eq!(denied["error"]["code"], "forbidden_permission");
    for body in [json!({"name":"x".repeat(201)}), json!({"bio":"fake"})] {
        let invalid = api(&router, &admin, "PATCH", ADA, body, 422).await;
        assert_eq!(invalid["error"]["code"], "invalid_request");
    }
    sqlx::query("UPDATE users SET lib_music=1,lib_audiobooks=0")
        .execute(app.db.write())
        .await
        .unwrap();
    for method in ["GET", "PATCH"] {
        let denied = api(&router, &admin, method, ADA, json!({}), 403).await;
        assert_eq!(denied["error"]["code"], "forbidden_library");
    }
    app.stop().await;
}

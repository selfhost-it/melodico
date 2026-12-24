mod common;
#[allow(dead_code)]
#[path = "audiobooks/fixture.rs"]
mod fixture;

use fixture::{api, get, start};
use serde_json::{Value, json};

const AUTHOR: &str = "/api/audiobooks?sort=added&author_id=1";
const RELATED: &str = "/api/audiobooks?sort=added&related_to=1";
const SIMILAR: &str = "/api/audiobooks/authors/1/similar";

#[tokio::test]
async fn filtered_pages_keep_order_counts_and_personal_fields() {
    let (app, router, cookie) = start().await;
    sqlx::raw_sql(
        r#"UPDATE audiobooks SET series='Winter',added_at=10 WHERE id=1;
           UPDATE audiobooks SET authors='["B","ADA NORTH","Ada North"]',added_at=9 WHERE id=2;
           INSERT INTO audiobooks(folder_path,title,kind,duration_ms,authors,series,added_at,missing_since)
           VALUES ('3','Volume','files',10,'[]','Winter',12,NULL),
                  ('4','Other series','files',10,'["B"]','winter',15,NULL),
                  ('5','Other book','files',10,'[]',NULL,14,NULL),
                  ('6','Missing','files',10,'["Ada North"]','Winter',11,10);"#,
    )
    .execute(app.db.write())
    .await
    .unwrap();
    api(
        &router,
        &cookie,
        "PUT",
        "/api/audiobooks/1/progress",
        json!({"position_ms":1200}),
        200,
    )
    .await;
    let full = get(&router, &cookie, "/api/audiobooks?sort=added").await;
    let cards = full["items"].as_array().unwrap();
    let card = |id| cards.iter().find(|b| b["id"] == json!(id)).unwrap().clone();
    assert_eq!(
        get(&router, &cookie, AUTHOR).await,
        json!({"total":2,"items":[card(1),card(2)]})
    );
    assert_eq!(
        get(&router, &cookie, RELATED).await,
        json!({"total":3,"items":[card(3),card(1),card(2)]})
    );
    for (offset, id) in [3, 1, 2].into_iter().enumerate() {
        let path = format!("{RELATED}&limit=1&offset={offset}");
        assert_eq!(
            get(&router, &cookie, &path).await,
            json!({"total":3,"items":[card(id)]})
        );
    }
    assert_eq!(
        get(&router, &cookie, "/api/audiobooks?related_to=3&sort=added").await,
        json!({"total":2,"items":[card(3),card(1)]})
    );
    for id in [5, 6, 99] {
        let path = format!("/api/audiobooks?related_to={id}");
        assert_eq!(
            get(&router, &cookie, &path).await,
            json!({"total":0,"items":[]})
        );
    }
    let (other, _) = app.user("other", "user").await;
    let other_cookie = app.cookie(other, None, None).await;
    for path in [AUTHOR, RELATED] {
        let filter = format!("{path}&status=in_progress");
        assert_eq!(
            get(&router, &cookie, &filter).await,
            json!({"total":1,"items":[card(1)]})
        );
        assert_eq!(
            get(&router, &other_cookie, &filter).await,
            json!({"total":0,"items":[]})
        );
    }
    app.stop().await;
}

#[tokio::test]
async fn shared_genres_count_each_book_once_and_keep_every_candidate_for_the_portrait() {
    let (app, router, cookie) = start().await;
    assert_eq!(get(&router, &cookie, SIMILAR).await, json!([]));
    sqlx::raw_sql(
        r#"UPDATE audiobooks SET genre='Fantasy',added_at=10;
           UPDATE audiobooks SET authors='["Ada North","B","b","C"]' WHERE id=2;
           INSERT INTO audiobooks(folder_path,title,kind,duration_ms,authors,genre,series,added_at,missing_since)
           VALUES ('3','Volume','files',10,'["B"]','Fantasy',NULL,9,NULL),
                  ('4','First','files',10,'["B"]','History','Winter',12,NULL),
                  ('5','Other','files',10,'["D"]','fantasy',NULL,15,NULL),
                  ('6','Missing','files',10,'["B","D"]','Fantasy',NULL,11,10);
           UPDATE audiobook_authors SET display_name='Shared',sort_name='Bee' WHERE name='B';
           UPDATE audiobook_authors SET display_name='Shared' WHERE name='C';"#,
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let result = get(&router, &cookie, SIMILAR).await;
    let result = result.as_array().unwrap();
    assert_eq!(result.len(), 2);
    assert_ne!(result[0]["id"], result[1]["id"]);
    assert_eq!(result[0]["name"], result[1]["name"]);
    assert_eq!(result[0]["sort_name"], "Bee");
    assert_eq!(result[0]["count"], 2);
    assert_eq!(result[1]["count"], 1);
    assert_eq!(result[0]["titles"].as_array().unwrap().len(), 3);
    assert_eq!(
        result[0]["titles"][0],
        json!({"title":"First","series":"Winter","series_index":null,"year":null})
    );
    assert_eq!(
        get(&router, &cookie, "/api/audiobooks/authors/999/similar").await,
        json!([])
    );
    app.stop().await;
}

#[tokio::test]
async fn selections_require_a_session_and_access_to_audiobooks() {
    let (app, router, cookie) = start().await;
    sqlx::query("UPDATE users SET lib_music=1,lib_audiobooks=0")
        .execute(app.db.write())
        .await
        .unwrap();
    for path in [AUTHOR, RELATED, SIMILAR] {
        let denied = api(&router, "", "GET", path, Value::Null, 401).await;
        assert_eq!(denied["error"]["code"], "unauthorized");
        let denied = api(&router, &cookie, "GET", path, Value::Null, 403).await;
        assert_eq!(denied["error"]["code"], "forbidden_library");
    }
    app.stop().await;
}
